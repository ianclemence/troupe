//! The capability registry and its dispatcher.
//!
//! [`Registry::dispatch`] is the **only** path from any interface to a side
//! effect. It resolves the capability, enforces the permission tier, refuses
//! human-only operations to agents, requires an approval that a caller cannot
//! supply for a remote or destructive operation, enforces the spend budget and
//! writes an audit row for every attempt, refused or not.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::capability::*;
use crate::core_ctx::{schema_of, Ctx};
use crate::error::{Result, TroupeError};
use crate::store::{now, AuditRecord, ApprovalRow};

/// Every capability troupe knows about.
pub struct Registry {
    caps: BTreeMap<String, Arc<Capability>>,
}

/// A capability being declared, with typed arguments whose schema is derived.
#[must_use = "a capability is registered by calling .handlers(...)"]
pub struct Define<'r, A> {
    registry: &'r mut Registry,
    builder: CapabilityBuilder,
    _args: std::marker::PhantomData<fn() -> A>,
}

impl Registry {
    /// Begin declaring a capability whose arguments deserialize into `A`.
    pub fn define<A>(&mut self, id: &str, summary: &str) -> Define<'_, A> {
        Define {
            registry: self,
            builder: Capability::builder(id, summary),
            _args: std::marker::PhantomData,
        }
    }

    /// Add a capability built by hand.
    pub fn register(&mut self, cap: Capability) -> Result<()> {
        if self.caps.contains_key(&cap.id) {
            return Err(TroupeError::internal(format!(
                "capability `{}` is already registered",
                cap.id
            )));
        }
        self.caps.insert(cap.id.clone(), Arc::new(cap));
        Ok(())
    }

    pub fn register_many(&mut self, caps: Vec<Capability>) -> Result<()> {
        for c in caps {
            self.register(c)?;
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Arc<Capability>> {
        self.caps.get(id).cloned()
    }

    pub fn len(&self) -> usize {
        self.caps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.caps.is_empty()
    }

    /// Search by free text and/or group, returning summaries.
    pub fn search(&self, query: Option<&str>, group: Option<&str>, limit: usize) -> Vec<Value> {
        let q = query.map(|s| s.to_lowercase());
        self.caps
            .values()
            .filter(|c| match group {
                Some(g) => c.group == g || c.group.starts_with(&format!("{g}.")),
                None => true,
            })
            .filter(|c| match &q {
                Some(q) => {
                    c.id.to_lowercase().contains(q)
                        || c.summary.to_lowercase().contains(q)
                        || c.description.to_lowercase().contains(q)
                }
                None => true,
            })
            .take(limit)
            .map(|c| {
                json!({
                    "id": c.id, "group": c.group, "summary": c.summary,
                    "tier": c.tier.as_str(), "requires_approval": c.tier.requires_approval(),
                    "agent_safe": c.agent_safe, "human_only": c.human_only,
                    "idempotent": c.idempotent, "supports_dry_run": c.supports_dry_run,
                })
            })
            .collect()
    }

    /// The domains and how many capabilities each holds.
    pub fn groups(&self) -> Vec<Value> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for c in self.caps.values() {
            *counts.entry(c.group.as_str()).or_default() += 1;
        }
        counts
            .into_iter()
            .map(|(g, n)| json!({ "group": g, "capabilities": n }))
            .collect()
    }

    // ---- dispatch --------------------------------------------------------

    /// Dispatch an invocation with no approval. For a human at the CLI the
    /// caller passes `Approval::Granted` when `--yes` was given.
    pub fn dispatch(
        &self,
        ctx: &Ctx,
        req: &InvokeRequest,
        approval: Approval,
    ) -> Result<InvokeResult> {
        self.dispatch_inner(ctx, req, approval, false)
    }

    /// Called by the approval flow: the stored invocation is replayed with a
    /// granted approval. A denied token goes through `dispatch` with `Denied`.
    fn dispatch_inner(
        &self,
        ctx: &Ctx,
        req: &InvokeRequest,
        approval: Approval,
        _from_approval: bool,
    ) -> Result<InvokeResult> {
        let cap = self
            .get(&req.id)
            .ok_or_else(|| TroupeError::not_found(format!("no capability `{}`", req.id)))?;

        let started = std::time::Instant::now();
        let started_at = now();
        let result = self.check_and_run(ctx, req, approval, &cap);
        let duration_ms = started.elapsed().as_millis() as i64;
        let outcome_label = match &result {
            Ok(r) if r.approval_token.is_some() => "approval_required",
            Ok(r) if r.dry_run => "plan",
            Ok(_) => "ok",
            Err(TroupeError::ApprovalRequired { .. }) => "approval_required",
            Err(_) => "failed",
        };
        self.record(ctx, req, &cap, &result, &started_at, duration_ms, outcome_label);
        result
    }

    fn check_and_run(
        &self,
        ctx: &Ctx,
        req: &InvokeRequest,
        approval: Approval,
        cap: &Arc<Capability>,
    ) -> Result<InvokeResult> {
        // 1. A human explicitly declined. Never proceed.
        if approval == Approval::Denied {
            return Err(TroupeError::denied(format!(
                "`{}` was declined by the operator",
                cap.id
            )));
        }

        // 2. Human-only operations can never be performed by an agent, and no
        //    approval can satisfy this check.
        if cap.human_only && ctx.actor.is_agent() {
            return Err(TroupeError::denied(format!(
                "`{}` is human-only and cannot be performed by an agent",
                cap.id
            )));
        }
        if !cap.agent_safe && ctx.actor.is_agent() {
            return Err(TroupeError::denied(format!(
                "`{}` is not available to agents",
                cap.id
            )));
        }

        // 3. Arguments checked at the one boundary every caller crosses.
        if !cap.args_schema.is_null() {
            crate::schema::validate(&cap.args_schema, &req.args)?;
        }

        // 4. Sensitive tiers require an approval only a human can produce.
        let mut needs_approval = cap.tier.requires_approval();
        let has_granted = approval == Approval::Granted;

        // Per-action spend threshold: even a capability whose tier does not
        // require approval is gated when its plan estimates at or above the
        // configured threshold (0 disables the extra gate).
        if !needs_approval && !req.dry_run && ctx.settings.approval_threshold_usd > 0.0 {
            if let Ok(p) = cap.handler.plan(ctx, &req.args) {
                if p.estimated_usd.map(|e| e >= ctx.settings.approval_threshold_usd).unwrap_or(false) {
                    needs_approval = true;
                }
            }
        }

        if needs_approval && !req.dry_run && !has_granted {
            // A person at the CLI is asked; an agent gets a plan plus a token
            // queued for a human and no side effect.
            let mut plan = cap.handler.plan(ctx, &req.args)?;
            plan.requires_approval = true;
            let token = self.queue_approval(ctx, cap, req, &plan)?;
            return Err(TroupeError::ApprovalRequired {
                capability: cap.id.clone(),
                reason: format!(
                    "`{}` is a {} operation and requires explicit human approval (approval token: {token})",
                    cap.id,
                    cap.tier.as_str()
                ),
                token: Some(token),
            });
        }

        if req.dry_run && !cap.supports_dry_run {
            return Err(TroupeError::unsupported(format!(
                "`{}` does not support dry runs",
                cap.id
            )));
        }

        // 4b. A capability that requires an idempotency key refuses a call that
        //     arrives without one: the key is what lets a retried request (a
        //     dropped connection, a double click, a re-dispatched approval) be
        //     recognised as the same call instead of running twice.
        if !req.dry_run && cap.requires_idempotency_key && req.idempotency_key.as_deref().map(str::trim).unwrap_or("").is_empty() {
            return Err(TroupeError::invalid(format!(
                "`{}` requires an idempotency key (x-idempotency-key / --idempotency-key / idempotency_key) so a retry cannot run it twice",
                cap.id
            )));
        }

        // 5. Idempotency, checked only after the actor and approval gates above:
        //    a replayed result is still the caller's own earlier result. The key
        //    is scoped to the actor so one actor's replay can never answer
        //    another actor's call, and the replay is audited like any attempt.
        if let Some(key) = &req.idempotency_key {
            let scoped = scoped_key(&ctx.actor.id, key);
            if let Some((hash, prev)) = ctx.store.idempotent_lookup(&scoped, &cap.id)? {
                if hash != args_identity(&req.args) {
                    return Err(TroupeError::conflict(format!(
                        "idempotency key `{key}` was used for `{}` with different arguments",
                        cap.id
                    )));
                }
                let plan = prev.get("plan").cloned().and_then(|v| serde_json::from_value(v).ok());
                let outcome = prev.get("outcome").cloned().and_then(|v| serde_json::from_value(v).ok());
                return Ok(InvokeResult { capability: cap.id.clone(), dry_run: false, plan, outcome, approval_token: None });
            }
        }

        // 6. Budget check, before any handler that spends can run.
        if !req.dry_run {
            self.check_budget(ctx, req, cap)?;
        }

        let run_ctx = Ctx {
            store: ctx.store.clone(),
            paths: ctx.paths.clone(),
            settings: ctx.settings.clone(),
            actor: ctx.actor.clone(),
            surface: ctx.surface,
            run_id: req.run_id.clone().or_else(|| ctx.run_id.clone()),
            dry_run: req.dry_run,
            approval_granted: has_granted,
            http: ctx.http.clone(),
        };
        let result = if req.dry_run {
            let mut plan = cap.handler.plan(&run_ctx, &req.args)?;
            if cap.tier.requires_approval() {
                plan.requires_approval = true;
            }
            InvokeResult { capability: cap.id.clone(), dry_run: true, plan: Some(plan), outcome: None, approval_token: None }
        } else {
            let outcome = cap.handler.apply(&run_ctx, &req.args)?;
            let r = InvokeResult { capability: cap.id.clone(), dry_run: false, plan: None, outcome: Some(outcome), approval_token: None };
            if let Some(key) = &req.idempotency_key {
                let scoped = scoped_key(&ctx.actor.id, key);
                let _ = ctx.store.idempotent_store(&scoped, &cap.id, &args_identity(&req.args), &json!({"outcome": r.outcome}));
            }
            r
        };
        Ok(result)
    }

    /// If the spend ledger would exceed the configured budget, refuse before
    /// a handler can spend. The estimate comes from the handler's own plan.
    fn check_budget(&self, ctx: &Ctx, req: &InvokeRequest, cap: &Arc<Capability>) -> Result<()> {
        let cap_usd = ctx.settings.budget_cap_usd;
        if cap_usd <= 0.0 {
            return Ok(());
        }
        let total = ctx.store.spend_total(None)?;
        if total >= cap_usd {
            return Err(TroupeError::budget(format!(
                "total spend ${total:.2} has reached the ${cap_usd:.2} budget cap; raise it or reset the ledger"
            )));
        }
        if let Ok(plan) = cap.handler.plan(ctx, &req.args) {
            if let Some(est) = plan.estimated_usd {
                if total + est > cap_usd {
                    return Err(TroupeError::budget(format!(
                        "this action estimates ${est:.2} and would take spend from ${total:.2} past the ${cap_usd:.2} cap"
                    )));
                }
            }
        }
        Ok(())
    }

    fn queue_approval(&self, ctx: &Ctx, cap: &Capability, req: &InvokeRequest, plan: &Plan) -> Result<String> {
        let token = format!("apr_{}", uuid::Uuid::new_v4().simple());
        let row = ApprovalRow {
            token: token.clone(),
            capability: cap.id.clone(),
            args: req.args.clone(),
            actor: ctx.actor.id.clone(),
            surface: ctx.surface.as_str().to_string(),
            plan: serde_json::to_value(plan).unwrap_or(Value::Null),
            state: "pending".into(),
            created_at: now(),
            decided_at: None,
            result: None,
            idempotency_key: req.idempotency_key.clone(),
        };
        ctx.store.insert_approval(&row)?;
        Ok(token)
    }

    /// Approve a token as a human: replay the *stored* invocation with
    /// `Approval::Granted`. What was displayed and what executes cannot differ
    /// because the executing arguments never come back from the client.
    pub fn approve(&self, ctx: &Ctx, token: &str) -> Result<InvokeResult> {
        if ctx.actor.is_agent() {
            return Err(TroupeError::denied("an agent cannot approve its own operation"));
        }
        // Atomically claim the token *before* running anything: the UPDATE
        // is guarded by state='pending', so concurrent approves (two HTTP
        // requests, CLI + web on the same store) cannot both execute. A
        // claimed token is consumed even if the replay then fails — the
        // error is recorded on the token and a fresh call must be queued.
        let row = match ctx.store.claim_approval(token)? {
            Some(row) => row,
            None => {
                let existing = ctx.store.get_approval(token)?;
                return Err(match existing {
                    None => TroupeError::not_found(format!("no approval token `{token}`")),
                    Some(r) => TroupeError::conflict(format!("approval token `{token}` is already {}", r.state)),
                });
            }
        };
        let cap = self
            .get(&row.capability)
            .ok_or_else(|| TroupeError::not_found(format!("no capability `{}`", row.capability)))?;
        let human_ctx = Ctx {
            store: ctx.store.clone(),
            paths: ctx.paths.clone(),
            settings: ctx.settings.clone(),
            actor: Actor::human(ctx.surface),
            surface: ctx.surface,
            run_id: ctx.run_id.clone(),
            dry_run: false,
            approval_granted: false,
            http: ctx.http.clone(),
        };
        let req = InvokeRequest { id: cap.id.clone(), args: row.args.clone(), dry_run: false, run_id: ctx.run_id.clone(), idempotency_key: row.idempotency_key.clone() };
        match self.dispatch(&human_ctx, &req, Approval::Granted) {
            Ok(result) => {
                let _ = ctx.store.set_approval_result(token, &json!({"outcome": result.outcome}));
                Ok(result)
            }
            Err(e) => {
                let _ = ctx.store.set_approval_result(token, &json!({"error": e.to_json()}));
                Err(e)
            }
        }
    }

    /// Decline a token as a human. The refusal is recorded in the audit trail.
    pub fn deny(&self, ctx: &Ctx, token: &str) -> Result<()> {
        if ctx.actor.is_agent() {
            return Err(TroupeError::denied("an agent cannot decide approvals"));
        }
        let row = ctx
            .store
            .get_approval(token)?
            .ok_or_else(|| TroupeError::not_found(format!("no approval token `{token}`")))?;
        if row.state != "pending" {
            return Err(TroupeError::conflict(format!("approval token `{token}` is already {}", row.state)));
        }
        let cap = self
            .get(&row.capability)
            .ok_or_else(|| TroupeError::not_found(format!("no capability `{}`", row.capability)))?;
        // Decide first (pending-guarded), then dispatch the decline so it
        // is audited. A concurrent approve after this point loses the claim.
        if !ctx.store.decide_approval(token, "denied", None)? {
            return Err(TroupeError::conflict(format!("approval token `{token}` is already decided")));
        }
        let human_ctx = Ctx {
            store: ctx.store.clone(),
            paths: ctx.paths.clone(),
            settings: ctx.settings.clone(),
            actor: Actor::human(ctx.surface),
            surface: ctx.surface,
            run_id: ctx.run_id.clone(),
            dry_run: false,
            approval_granted: false,
            http: ctx.http.clone(),
        };
        let req = InvokeRequest { id: cap.id.clone(), args: row.args.clone(), dry_run: false, run_id: ctx.run_id.clone(), idempotency_key: row.idempotency_key.clone() };
        let _ = self.dispatch(&human_ctx, &req, Approval::Denied);
        Ok(())
    }

    fn record(
        &self,
        ctx: &Ctx,
        req: &InvokeRequest,
        cap: &Capability,
        result: &Result<InvokeResult>,
        at: &str,
        duration_ms: i64,
        outcome: &str,
    ) {
        let (result_value, error_code) = match result {
            Ok(r) => (r.to_json(), None),
            Err(e) => (e.to_json(), Some(e.code().to_string())),
        };
        let record = AuditRecord {
            at: at.to_string(),
            actor: ctx.actor.id.clone(),
            surface: ctx.surface.as_str().to_string(),
            capability: cap.id.clone(),
            tier: cap.tier.as_str().to_string(),
            effect: cap.effect.as_str().to_string(),
            dry_run: req.dry_run,
            outcome: outcome.to_string(),
            error_code,
            duration_ms,
            args: redact(&req.args),
            result: result_value,
            // The request's own run id wins (CLI `--run`, HTTP `run`), else the
            // context's (the pipeline actor running inside a run).
            run_id: req.run_id.clone().or_else(|| ctx.run_id.clone()),
        };
        if let Err(e) = ctx.store.insert_audit(&record) {
            // The side effect already ran; never swallow an audit failure silently.
            eprintln!("troupe: WARNING audit insert failed for {}: {e}", cap.id);
        }
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub fn new() -> Self {
        Self { caps: BTreeMap::new() }
    }
}

impl<A> Define<'_, A> {
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.builder = self.builder.description(text);
        self
    }
    pub fn group(mut self, group: &str) -> Self {
        self.builder = self.builder.group(group);
        self
    }
    pub fn tier(mut self, tier: Tier) -> Self {
        self.builder = self.builder.tier(tier);
        self
    }
    pub fn effect(mut self, effect: Effect) -> Self {
        self.builder = self.builder.effect(effect);
        self
    }
    pub fn agent_safe(mut self) -> Self {
        self.builder = self.builder.agent_safe(true);
        self
    }
    pub fn human_only(mut self) -> Self {
        self.builder = self.builder.human_only(true);
        self
    }
    pub fn dry_run(mut self) -> Self {
        self.builder = self.builder.dry_run(true);
        self
    }
    pub fn idempotent(mut self) -> Self {
        self.builder = self.builder.idempotent(true);
        self
    }
    /// The capability is only safe to call with an idempotency key; calls
    /// without one are refused (so a retry can dedupe instead of running twice).
    pub fn requires_idempotency_key(mut self) -> Self {
        self.builder = self.builder.requires_idempotency_key(true);
        self
    }

    /// Supply typed plan and apply handlers.
    pub fn handlers<P, Q>(self, plan: P, apply: Q) -> Result<()>
    where
        A: for<'de> serde::Deserialize<'de> + schemars::JsonSchema + Send + Sync + 'static,
        P: Fn(&Ctx, &A) -> Result<Plan> + Send + Sync + 'static,
        Q: Fn(&Ctx, &A) -> Result<Outcome> + Send + Sync + 'static,
    {
        let schema = schema_of::<A>();
        let builder = self.builder.args_schema(schema);
        if builder.tier_requires_approval() && !builder.supports_dry_run() {
            return Err(TroupeError::internal(format!(
                "capability `{}` requires approval but cannot produce a plan",
                builder.id()
            )));
        }
        let cap = builder.finish(Arc::new(TypedHandlers::<'_, A, P, Q> {
            plan,
            apply,
            _p: std::marker::PhantomData,
        }));
        self.registry.register(cap)
    }
}

/// Glue that parses untyped JSON into the typed argument struct.
struct TypedHandlers<'a, A, P, Q> {
    plan: P,
    apply: Q,
    _p: std::marker::PhantomData<&'a A>,
}

impl<A, P, Q> Handlers for TypedHandlers<'_, A, P, Q>
where
    A: for<'de> serde::Deserialize<'de> + Send + Sync,
    P: Fn(&Ctx, &A) -> Result<Plan> + Send + Sync,
    Q: Fn(&Ctx, &A) -> Result<Outcome> + Send + Sync,
{
    fn plan(&self, ctx: &Ctx, args: &Value) -> Result<Plan> {
        (self.plan)(ctx, &ctx.parse::<A>(args)?)
    }
    fn apply(&self, ctx: &Ctx, args: &Value) -> Result<Outcome> {
        (self.apply)(ctx, &ctx.parse::<A>(args)?)
    }
}

impl CapabilityBuilder {
    /// Finalize a declaration whose handlers are already attached, checking the
    /// approval/plan invariant.
    pub fn build_checked(self) -> Result<Capability> {
        if self.tier_requires_approval() && !self.supports_dry_run() {
            return Err(TroupeError::internal(format!(
                "capability `{}` requires approval but cannot produce a plan",
                self.id()
            )));
        }
        Ok(self.finish(Arc::new(NoHandler)))
    }
}

/// A handler that refuses, for a declaration that did not supply one.
struct NoHandler;

impl Handlers for NoHandler {
    fn plan(&self, _: &Ctx, _: &Value) -> Result<Plan> {
        Err(TroupeError::internal("capability has no plan handler"))
    }
    fn apply(&self, _: &Ctx, _: &Value) -> Result<Outcome> {
        Err(TroupeError::internal("capability has no apply handler"))
    }
}

/// The store key for an idempotency key: scoped to the actor so two actors
/// cannot replay each other's results, while the caller keeps using the plain
/// key it supplied.
fn scoped_key(actor: &str, key: &str) -> String {
    format!("{actor}\u{1f}{key}")
}

/// A stable hash of arguments, for idempotency checks.
pub fn args_identity(v: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(canonical(v).as_bytes());
    hex::encode(h.finalize())
}

fn canonical(v: &Value) -> String {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys.iter().map(|k| format!("\"{k}\":{}", canonical(&map[*k]))).collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// Redact values that look like credentials before they are written to the
/// audit trail.
pub fn redact(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                let lk = k.to_lowercase();
                if lk.contains("key") || lk.contains("secret") || lk.contains("token") || lk.contains("password") || lk == "authorization" {
                    out.insert(k.clone(), Value::String("[redacted]".into()));
                } else {
                    out.insert(k.clone(), redact(val));
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(redact).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::core_ctx::Ctx;
    use crate::paths::Paths;
    use crate::store::Store;
    use serde::Deserialize;

    fn ctx() -> Ctx {
        let store = Store::open_in_memory().unwrap();
        Ctx::new(
            Arc::new(store),
            Arc::new(Paths::rooted("C:/tmp/troupe-test")),
            Arc::new(Settings::default()),
            Actor::human(Surface::Cli),
            Surface::Cli,
        )
    }

    #[derive(Debug, Deserialize, schemars::JsonSchema)]
    struct Echo {
        text: String,
    }

    #[test]
    fn a_read_capability_runs_for_anyone_and_is_audited() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.echo", "Say it back")
            .description("echo")
            .group("demo")
            .tier(Tier::Read)
            .effect(Effect::Read)
            .agent_safe()
            .idempotent()
            .handlers(
                |_, a| Ok(Plan::new(format!("echo {}", a.text))),
                |_, a| Ok(Outcome::with_data("echoed", json!({"text": a.text}))),
            )
            .unwrap();
        let c = ctx();
        let r = reg.dispatch(&c, &InvokeRequest::new("demo.echo").args(json!({"text": "hi"})), Approval::NotRequired).unwrap();
        assert_eq!(r.outcome.unwrap().data["text"], "hi");
        assert_eq!(c.store.recent_audit(10).unwrap().len(), 1);
    }

    #[test]
    fn a_remote_capability_is_refused_without_approval_and_returns_a_token() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.spend", "Spend")
            .group("demo")
            .tier(Tier::Remote)
            .effect(Effect::Remote)
            .agent_safe()
            .handlers(
                |_, _| Ok(Plan::new("spend $1").estimated(1.0)),
                |_, _| Ok(Outcome::with_data("spent", json!({"ok": true}))),
            )
            .unwrap();
        let mut c = ctx();
        c.actor = Actor::agent("claude");
        c.surface = Surface::Mcp;
        let err = reg.dispatch(&c, &InvokeRequest::new("demo.spend").args(json!({"text": "x"})), Approval::NotRequired).unwrap_err();
        assert_eq!(err.code(), "approval_required");
        let token = c.store.list_approvals(Some("pending")).unwrap()[0].token.clone();
        // An agent cannot approve, even presenting the token its own call queued.
        assert!(reg.approve(&c, &token).is_err(), "agent ctx must not approve");
        // A human approves: runs the stored invocation.
        let mut hc = c.clone();
        hc.actor = Actor::human(Surface::Cli);
        hc.surface = Surface::Cli;
        let r = reg.approve(&hc, &token).unwrap();
        assert!(r.outcome.is_some());
        // The token is single-use.
        assert!(reg.approve(&hc, &token).is_err());
    }

    #[test]
    fn a_human_only_capability_refuses_an_agent_even_with_an_approval() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.admin", "Admin")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .human_only()
            .handlers(|_, _| Ok(Plan::new("admin")), |_, _| Ok(Outcome::ok("done")))
            .unwrap();
        let mut c = ctx();
        c.actor = Actor::agent("x");
        let err = reg.dispatch(&c, &InvokeRequest::new("demo.admin").args(json!({"text": "x"})), Approval::Granted).unwrap_err();
        assert_eq!(err.code(), "denied");
    }

    #[test]
    fn a_dry_run_returns_a_plan_without_running() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.plan", "Plan")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .handlers(
                |_, _| Ok(Plan::new("plan").step("step 1")),
                |_, _| panic!("apply must not run for a dry run"),
            )
            .unwrap();
        let c = ctx();
        let r = reg.dispatch(&c, &InvokeRequest::new("demo.plan").args(json!({"text": "x"})).dry_run(true), Approval::NotRequired).unwrap();
        assert!(r.dry_run);
        assert_eq!(r.plan.unwrap().steps, vec!["step 1"]);
    }

    #[test]
    fn bad_arguments_are_refused_before_the_handler_runs() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.strict", "Strict")
            .group("demo")
            .tier(Tier::Read)
            .effect(Effect::Read)
            .handlers(|_, _| Ok(Plan::new("x")), |_, _| panic!("no"))
            .unwrap();
        let c = ctx();
        let err = reg.dispatch(&c, &InvokeRequest::new("demo.strict").args(json!({"text": 3})), Approval::NotRequired).unwrap_err();
        assert_eq!(err.code(), "invalid_request");
    }

    #[test]
    fn the_budget_cap_refuses_a_spend_before_the_handler_runs() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.big", "Big")
            .group("demo")
            .tier(Tier::Remote)
            .effect(Effect::Remote)
            .handlers(
                |_, _| Ok(Plan::new("big").estimated(5.0)),
                |_, _| Ok(Outcome::ok("ran")),
            )
            .unwrap();
        let mut c = ctx();
        Arc::get_mut(&mut c.settings).unwrap().budget_cap_usd = 1.0;
        let err = reg.dispatch(&c, &InvokeRequest::new("demo.big").args(json!({"text": "x"})), Approval::Granted).unwrap_err();
        assert_eq!(err.code(), "budget_exceeded");
    }

    #[test]
    fn idempotency_returns_the_first_result() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.once", "Once")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .idempotent()
            .handlers(|_, _| Ok(Plan::new("once")), |_, _| Ok(Outcome::ok("ran once")))
            .unwrap();
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RAN: AtomicUsize = AtomicUsize::new(0);
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.once2", "Once")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .idempotent()
            .handlers(
                |_, _| Ok(Plan::new("once")),
                |_, _| {
                    RAN.fetch_add(1, Ordering::SeqCst);
                    Ok(Outcome::ok("ran once"))
                },
            )
            .unwrap();
        let c = ctx();
        let req = InvokeRequest::new("demo.once2").args(json!({"text": "x"})).idempotency_key("k1");
        let r1 = reg.dispatch(&c, &req, Approval::NotRequired).unwrap();
        let r2 = reg.dispatch(&c, &req, Approval::NotRequired).unwrap();
        assert_eq!(RAN.load(Ordering::SeqCst), 1, "the handler must run once");
        assert_eq!(r1.outcome.unwrap().summary, r2.outcome.unwrap().summary);
        // Both attempts are audited: the run and the replay.
        assert_eq!(c.store.recent_audit(10).unwrap().len(), 2, "a replay is audited like any attempt");
    }

    #[test]
    fn a_capability_that_requires_an_idempotency_key_refuses_a_call_without_one() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.spendy", "Spendy")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .agent_safe()
            .idempotent()
            .requires_idempotency_key()
            .handlers(|_, _| Ok(Plan::new("runs")), |ctx, a| {
                let n = ctx.store.list_runs(100).unwrap().len();
                ctx.store.create_run(&format!("run_{n}"), &a.text, "demo").unwrap();
                Ok(Outcome::ok("ran"))
            })
            .unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let c = Ctx::new(store.clone(), Arc::new(Paths::rooted("C:/tmp/troupe-test")), Arc::new(Settings::default()), Actor::human(Surface::Cli), Surface::Cli);
        // No key: refused, nothing ran.
        let e = reg.dispatch(&c, &InvokeRequest::new("demo.spendy").args(json!({"text": "x"})), Approval::NotRequired).unwrap_err();
        assert!(e.to_string().contains("requires an idempotency key"), "{e}");
        assert!(store.list_runs(10).unwrap().is_empty());
        // A dry run still plans without a key.
        let dry = reg.dispatch(&c, &InvokeRequest::new("demo.spendy").args(json!({"text": "x"})).dry_run(true), Approval::NotRequired).unwrap();
        assert!(dry.plan.is_some());
        // With a key it runs once; the same key and args replay the stored outcome.
        let req = InvokeRequest::new("demo.spendy").args(json!({"text": "x"})).idempotency_key("retry-1");
        reg.dispatch(&c, &req, Approval::NotRequired).unwrap();
        reg.dispatch(&c, &req, Approval::NotRequired).unwrap();
        assert_eq!(store.list_runs(10).unwrap().len(), 1, "a retry with the same key must not run twice");
    }
    #[test]
    fn an_approved_replay_carries_the_original_idempotency_key() {
        // Regression: approve() rebuilt the request with no key, so a gated
        // capability that requires a key failed AFTER approval. The queued
        // approval now stores the key and the replay carries it.
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.gated_spendy", "Gated spendy")
            .group("demo")
            .tier(Tier::Remote)
            .effect(Effect::Remote)
            .agent_safe()
            .idempotent()
            .requires_idempotency_key()
            .handlers(|_, _| Ok(Plan::new("runs").requires_approval()), |ctx, a| {
                let n = ctx.store.list_runs(100).unwrap().len();
                ctx.store.create_run(&format!("run_{n}"), &a.text, "demo").unwrap();
                Ok(Outcome::ok("ran"))
            })
            .unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let c = Ctx::new(store.clone(), Arc::new(Paths::rooted("C:/tmp/troupe-test")), Arc::new(Settings::default()), Actor::human(Surface::Cli), Surface::Cli);
        let req = InvokeRequest::new("demo.gated_spendy").args(json!({"text": "x"})).idempotency_key("approve-1");
        let err = reg.dispatch(&c, &req, Approval::NotRequired).unwrap_err();
        let token = match &err {
            TroupeError::ApprovalRequired { token, .. } => token.clone().expect("approval token"),
            other => panic!("expected approval_required, got {other}"),
        };
        // Approving executes exactly once (and does not trip the key requirement).
        reg.approve(&c, &token).unwrap();
        assert_eq!(store.list_runs(10).unwrap().len(), 1);
        // A client retry with the same key replays instead of running again.
        // (Granted, because the approval gate intentionally sits before the
        // idempotency lookup: an agent must never replay a human's call.)
        reg.dispatch(&c, &req, Approval::Granted).unwrap();
        assert_eq!(store.list_runs(10).unwrap().len(), 1, "retry after approval must replay, not re-run");
    }

    #[test]
    fn idempotency_replay_is_scoped_to_the_actor() {
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.once3", "Once")
            .group("demo")
            .tier(Tier::Write)
            .effect(Effect::Write)
            .agent_safe()
            .idempotent()
            .handlers(|_, _| Ok(Plan::new("once")), |_, _| Ok(Outcome::ok("ran once")))
            .unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mk = |actor: Actor| Ctx::new(store.clone(), Arc::new(Paths::rooted("C:/tmp/troupe-test")), Arc::new(Settings::default()), actor, Surface::Cli);
        let c = mk(Actor::human(Surface::Cli));
        let other = mk(Actor::agent("claude"));
        let req = InvokeRequest::new("demo.once3").args(json!({"text": "x"})).idempotency_key("k1");
        reg.dispatch(&c, &req, Approval::NotRequired).unwrap();
        // A different actor with the same key and args does not get the stored result.
        let r = reg.dispatch(&other, &req, Approval::NotRequired).unwrap();
        assert!(r.outcome.is_some(), "the other actor runs its own call, not a replay");
        assert!(store.idempotent_lookup("human:cli\u{1f}k1", "demo.once3").unwrap().is_some());
        assert!(store.idempotent_lookup("agent:claude\u{1f}k1", "demo.once3").unwrap().is_some());
    }

    #[test]
    fn an_agent_cannot_replay_a_gated_call_with_its_idempotency_key() {
        // Regression: the replay once happened before the approval gate, so an
        // agent reusing a human's key got a success for a destructive action.
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.del", "Delete")
            .group("demo")
            .tier(Tier::Destructive)
            .effect(Effect::Data)
            .agent_safe()
            .handlers(|_, _| Ok(Plan::new("delete").destructive()), |_, _| Ok(Outcome::ok("deleted")))
            .unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mk = |actor: Actor| Ctx::new(store.clone(), Arc::new(Paths::rooted("C:/tmp/troupe-test")), Arc::new(Settings::default()), actor, Surface::Cli);
        let human = mk(Actor::human(Surface::Cli));
        let agent = mk(Actor::agent("claude"));
        let req = InvokeRequest::new("demo.del").args(json!({"text": "x"})).idempotency_key("del1");
        reg.dispatch(&human, &req, Approval::Granted).unwrap();
        let err = reg.dispatch(&agent, &req, Approval::NotRequired).unwrap_err();
        assert_eq!(err.code(), "approval_required", "the agent must be gated even when reusing the key");
    }

    #[test]
    fn granted_approval_still_requires_agent_safety_of_human() {
        // A human may run a Remote capability with Granted.
        let mut reg = Registry::new();
        reg.define::<Echo>("demo.remote", "Remote")
            .group("demo")
            .tier(Tier::Remote)
            .effect(Effect::Remote)
            .handlers(|_, _| Ok(Plan::new("r")), |_, _| Ok(Outcome::ok("ok")))
            .unwrap();
        let c = ctx();
        assert!(reg.dispatch(&c, &InvokeRequest::new("demo.remote").args(json!({"text": "x"})), Approval::Granted).is_ok());
    }
}
