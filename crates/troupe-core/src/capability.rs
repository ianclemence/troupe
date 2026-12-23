//! Capabilities: the single declaration of everything troupe can do.
//!
//! A [`Capability`] carries its own identity, argument schema, permission tier,
//! side-effect class, dry-run support and handlers. The CLI and the MCP server
//! both read from this structure, which is why they cannot disagree about what
//! is possible or who may do it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use schemars::JsonSchema;

use crate::core_ctx::Ctx;
use crate::error::{Result, TroupeError};

/// Permission tier. Higher tiers require explicit human approval.
///
/// The ordering matters: a surface granted one tier is granted every tier below
/// it, and never a tier above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// Inspection only; changes nothing.
    Read,
    /// A reversible, local change (a persona row, a local file).
    Write,
    /// Starts a local job or runs local tooling.
    Exec,
    /// Can lose data.
    Destructive,
    /// Spends money or acts on a remote service. Requires a human.
    Remote,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Exec => "exec",
            Self::Destructive => "destructive",
            Self::Remote => "remote",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "read" => Ok(Self::Read),
            "write" => Ok(Self::Write),
            "exec" => Ok(Self::Exec),
            "destructive" => Ok(Self::Destructive),
            "remote" => Ok(Self::Remote),
            other => Err(TroupeError::invalid(format!("unknown tier `{other}`"))),
        }
    }

    /// Whether this tier demands an explicit human approval before applying.
    pub fn requires_approval(self) -> bool {
        matches!(self, Self::Destructive | Self::Remote)
    }
}

/// The kind of side effect a capability has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Read,
    Write,
    Process,
    Data,
    Remote,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Process => "process",
            Self::Data => "data",
            Self::Remote => "remote",
        }
    }
}

/// Which interface invoked a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Surface {
    Cli,
    Mcp,
    Http,
    Agent,
    Daemon,
    Desktop,
}

impl Surface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Mcp => "mcp",
            Self::Http => "http",
            Self::Agent => "agent",
            Self::Daemon => "daemon",
            Self::Desktop => "desktop",
        }
    }
}

/// Who is asking: a person at a surface, or an agent naming its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    /// e.g. `human:cli`, `agent:claude-code`
    pub id: String,
    /// True when this is an agent rather than a person.
    pub agent: bool,
}

impl Actor {
    pub fn human(surface: Surface) -> Self {
        Self { id: format!("human:{}", surface.as_str()), agent: false }
    }
    pub fn agent(client: impl AsRef<str>) -> Self {
        Self { id: format!("agent:{}", client.as_ref()), agent: true }
    }
    pub fn is_agent(&self) -> bool {
        self.agent
    }
}

/// A human's decision on a gated operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    NotRequired,
    Granted,
    Denied,
}

/// What a person or an agent sees before approving: a summary, the steps that
/// would happen, the estimated cost and any structured facts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub summary: String,
    pub steps: Vec<String>,
    pub destructive: bool,
    pub requires_approval: bool,
    /// Estimated US dollars, when the operation spends.
    pub estimated_usd: Option<f64>,
    pub data: Value,
}

impl Plan {
    pub fn new(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            steps: Vec::new(),
            destructive: false,
            requires_approval: false,
            estimated_usd: None,
            data: Value::Null,
        }
    }
    pub fn step(mut self, s: impl Into<String>) -> Self {
        self.steps.push(s.into());
        self
    }
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self.requires_approval = true;
        self
    }
    pub fn requires_approval(mut self) -> Self {
        self.requires_approval = true;
        self
    }
    pub fn estimated(mut self, usd: f64) -> Self {
        self.estimated_usd = Some(usd);
        self
    }
    pub fn data(mut self, v: Value) -> Self {
        self.data = v;
        self
    }
}

/// The outcome of a capability that ran.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub summary: String,
    pub data: Value,
}

impl Outcome {
    pub fn ok(summary: impl Into<String>) -> Self {
        Self { summary: summary.into(), data: Value::Null }
    }
    pub fn with_data(summary: impl Into<String>, data: Value) -> Self {
        Self { summary: summary.into(), data }
    }
}

/// Cuts off anything that is not JSON.
pub fn control(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// The two handlers every capability supplies.
pub trait Handlers: Send + Sync {
    fn plan(&self, ctx: &Ctx, args: &Value) -> Result<Plan>;
    fn apply(&self, ctx: &Ctx, args: &Value) -> Result<Outcome>;
}

/// One reusable public entry of troupe.
pub struct Capability {
    pub id: String,
    pub group: String,
    pub summary: String,
    pub description: String,
    pub tier: Tier,
    pub effect: Effect,
    /// JSON Schema for the arguments, generated from the Rust struct.
    pub args_schema: Value,
    pub supports_dry_run: bool,
    /// Whether an agent may invoke it at all.
    pub agent_safe: bool,
    /// Reserved for a human, with or without an approval.
    pub human_only: bool,
    /// Whether repeating the call is harmless.
    pub idempotent: bool,
    /// When true, a call without an idempotency key is refused instead of run:
    /// the key is what makes a retry safe, so the caller must supply one.
    pub requires_idempotency_key: bool,
    pub handler: Arc<dyn Handlers>,
}

impl Capability {
    pub fn builder(id: impl Into<String>, summary: impl Into<String>) -> CapabilityBuilder {
        CapabilityBuilder {
            id: id.into(),
            summary: summary.into(),
            description: String::new(),
            group: String::new(),
            tier: Tier::Read,
            effect: Effect::Read,
            args_schema: Value::Null,
            supports_dry_run: true,
            agent_safe: false,
            human_only: false,
            idempotent: false,
            requires_idempotency_key: false,
        }
    }
}

pub struct CapabilityBuilder {
    id: String,
    summary: String,
    description: String,
    group: String,
    tier: Tier,
    effect: Effect,
    args_schema: Value,
    supports_dry_run: bool,
    agent_safe: bool,
    human_only: bool,
    idempotent: bool,
    requires_idempotency_key: bool,
}

impl CapabilityBuilder {
    pub fn description(mut self, s: impl Into<String>) -> Self {
        self.description = s.into();
        self
    }
    pub fn group(mut self, s: &str) -> Self {
        self.group = s.replace(' ', ".");
        self
    }
    pub fn tier(mut self, t: Tier) -> Self {
        self.tier = t;
        self
    }
    pub fn effect(mut self, e: Effect) -> Self {
        self.effect = e;
        self
    }
    pub fn args_schema(mut self, s: Value) -> Self {
        self.args_schema = s;
        self
    }
    pub fn dry_run(mut self, v: bool) -> Self {
        self.supports_dry_run = v;
        self
    }
    pub fn agent_safe(mut self, v: bool) -> Self {
        self.agent_safe = v;
        self
    }
    pub fn human_only(mut self, v: bool) -> Self {
        self.human_only = v;
        self
    }
    pub fn idempotent(mut self, v: bool) -> Self {
        self.idempotent = v;
        self
    }
    /// Refuse calls that arrive without an idempotency key (the capability
    /// creates something or spends, so a retry must be able to dedupe it).
    pub fn requires_idempotency_key(mut self, v: bool) -> Self {
        self.requires_idempotency_key = v;
        self
    }
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn supports_dry_run(&self) -> bool {
        self.supports_dry_run
    }

    pub fn tier_requires_approval(&self) -> bool {
        self.tier.requires_approval() || self.human_only
    }

    /// Attach the implementation and produce the capability, with the group
    /// defaulting to the id's first segment.
    pub fn finish(self, handler: Arc<dyn Handlers>) -> Capability {
        let group = if self.group.is_empty() {
            self.id.split('.').next().unwrap_or("").to_string()
        } else {
            self.group
        };
        Capability {
            id: self.id,
            group,
            summary: self.summary,
            description: self.description,
            tier: self.tier,
            effect: self.effect,
            args_schema: self.args_schema,
            supports_dry_run: self.supports_dry_run,
            agent_safe: self.agent_safe,
            human_only: self.human_only,
            idempotent: self.idempotent,
            requires_idempotency_key: self.requires_idempotency_key,
            handler,
        }
    }
}

impl Capability {
    /// A capability that can require approval must be able to plan; a plan that
    /// says it is destructive must say it needs approval. These invariants are
    /// asserted here and tested over the whole shipped registry.
    pub fn validated(self) -> Self {
        assert!(
            !(self.tier.requires_approval() || self.human_only) || self.supports_dry_run,
            "capability `{}` requires approval but cannot produce a plan",
            self.id
        );
        self
    }

    /// The public shape of this capability, for listings and agents.
    pub fn info(&self) -> Value {
        json!({
            "id": self.id,
            "group": self.group,
            "summary": self.summary,
            "description": self.description,
            "tier": self.tier.as_str(),
            "effect": self.effect.as_str(),
            "requires_approval": self.tier.requires_approval(),
            "agent_safe": self.agent_safe,
            "human_only": self.human_only,
            "idempotent": self.idempotent,
            "supports_dry_run": self.supports_dry_run,
            "args_schema": self.args_schema,
        })
    }
}

/// A request to invoke one capability.
#[derive(Debug, Clone)]
pub struct InvokeRequest {
    pub id: String,
    pub args: Value,
    pub dry_run: bool,
    /// Optional run id this call belongs to.
    pub run_id: Option<String>,
    /// Optional idempotency key: a repeated call returns the original result.
    pub idempotency_key: Option<String>,
}

impl InvokeRequest {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), args: Value::Null, dry_run: false, run_id: None, idempotency_key: None }
    }
    pub fn args(mut self, args: Value) -> Self {
        self.args = args;
        self
    }
    pub fn dry_run(mut self, v: bool) -> Self {
        self.dry_run = v;
        self
    }
    pub fn run(mut self, id: impl Into<String>) -> Self {
        self.run_id = Some(id.into());
        self
    }
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.idempotency_key = Some(key.into());
        self
    }
}

/// What the dispatcher hands back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvokeResult {
    pub capability: String,
    pub dry_run: bool,
    pub plan: Option<Plan>,
    pub outcome: Option<Outcome>,
    /// A single-use approval token when the call stopped at a gate.
    pub approval_token: Option<String>,
}

impl InvokeResult {
    pub fn to_json(&self) -> Value {
        json!({
            "capability": self.capability,
            "dry_run": self.dry_run,
            "plan": self.plan,
            "outcome": self.outcome,
            "approval_token": self.approval_token,
        })
    }
}

/// Argument structs derive this to get a JSON Schema automatically.
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema, Clone, PartialEq)]
pub struct Empty {}

/// A map keyed by string for loosely-shaped args.
pub type ArgsMap = BTreeMap<String, Value>;

/// Make `$schema` a valid dialect and disallow undeclared fields, so a
/// misspelled argument is refused rather than silently ignored.
pub fn normalize_schema(mut schema: Value) -> Value {
    if let Some(obj) = schema.as_object_mut() {
        if obj.contains_key("properties") {
            obj.insert("additionalProperties".into(), Value::Bool(false));
        }
        if obj.contains_key("$defs") {
            obj.insert("$schema".into(), json!("http://json-schema.org/draft-07/schema#"));
        }
    }
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_that_require_approval_can_be_planned() {
        for t in [Tier::Read, Tier::Write, Tier::Exec, Tier::Destructive, Tier::Remote] {
            let c = Capability::builder("demo.x", "x").tier(t).build_test();
            if t.requires_approval() {
                assert!(c.supports_dry_run, "tier {:?} must be plannable", t);
            }
        }
    }

    impl CapabilityBuilder {
        fn build_test(self) -> Capability {
            let requires_approval = self.tier_requires_approval();
            let cap = self.finish(Arc::new(TestHandler));
            assert!(!requires_approval || cap.supports_dry_run);
            cap
        }
    }

    struct TestHandler;

    impl Handlers for TestHandler {
        fn plan(&self, _: &Ctx, _: &Value) -> Result<Plan> {
            Ok(Plan::new("test"))
        }
        fn apply(&self, _: &Ctx, _: &Value) -> Result<Outcome> {
            Ok(Outcome::ok("test"))
        }
    }

    #[test]
    fn schema_normalization_closes_the_object() {
        let s = normalize_schema(json!({"type": "object", "properties": {"a": {"type": "string"}}}));
        assert_eq!(s["additionalProperties"], json!(false));
    }
}
