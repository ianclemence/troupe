//! Automation: a project on a clock.
//!
//! A person turns automation on for a project: a schedule (`daily 09:00`,
//! `weekdays 09:00`, `every 6h`, ...), a mode, and limits. Every tick:
//!
//! 1. the director reads the project (what is planned, produced, rendered);
//! 2. picks the next piece of work: plan the series if there is no structure,
//!    produce and render the first episode not rendered yet, or propose the
//!    next episode's content when everything is rendered;
//! 3. makes a plan and a budget estimate;
//! 4. in `plan_first` mode the plan is queued as an approval: the person
//!    approves and the work runs. In `go` mode the director proceeds at once.
//!
//! Limits, checked before anything spends: a run never starts while the last
//! automation run is still going; at most `max_runs_per_day` runs per day;
//! the automation's budget (falling back to the settings cap) must cover the
//! estimate; after `max_failures` failures in a row automation pauses itself.
//! Publishing is never automatic: studio.publish stays human-only.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

use crate::series::inner_call_for_team;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddAutomationArgs {
    /// Project id to keep moving.
    pub project: String,
    /// Name shown in the Automations list.
    pub name: Option<String>,
    /// Schedule: `every 30m`, `every 6h`, `daily 09:00`, `weekdays 09:00`, `mon,wed 18:00`.
    pub spec: String,
    /// `plan_first` (default): every run stops at a plan for you to approve, and a new plan replaces one still waiting. `go`: the director proceeds on its own; requires a positive `budget_usd`.
    pub mode: Option<String>,
    /// Maximum runs per day (default 3). The budget is still enforced per run.
    pub max_runs_per_day: Option<u32>,
    /// Budget for this automation's own runs in USD (default: the settings cap, which always applies to all spend). With `go` mode this is the ceiling for unattended spend and is required.
    pub budget_usd: Option<f64>,
    /// Consecutive failures before automation pauses itself (default 2).
    pub max_failures: Option<u32>,
    /// `video` (clips) or `image` (stills).
    pub visual_mode: Option<String>,
    /// Start paused (true) to review the settings first.
    pub paused: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateAutomationArgs {
    /// Automation id.
    pub id: String,
    pub name: Option<String>,
    pub spec: Option<String>,
    pub mode: Option<String>,
    pub max_runs_per_day: Option<u32>,
    pub budget_usd: Option<f64>,
    pub max_failures: Option<u32>,
    pub visual_mode: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EnableArgs {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListArgs {
    /// Only this project's automations.
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RunNowArgs {
    pub id: String,
    /// Do not start it if limits block it (default true).
    pub respect_limits: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TickArgs {}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<ListArgs>("automation.list", "List project automations")
        .description("Lists automations (project, schedule, mode, limits, next run, last result) and whether each is waiting for a plan approval. Free.")
        .group("automation")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List automations")),
            |ctx, a| {
                let list = ctx.store.list_automations(a.project.as_deref())?;
                let n = list.len();
                Ok(Outcome::with_data(format!("{n} automation(s)"), json!({"automations": list})))
            },
        )?;

    registry
        .define::<AddAutomationArgs>("automation.add", "Put a project on automation")
        .description("Turns on automation for a project: the production team keeps it moving on a schedule. The director studies what exists (planned, produced, rendered), makes a plan, and either waits for your approval (plan_first) or proceeds (go). Limits: runs per day, a budget, and a failure pause. Publishing is never automatic. Free to add; runs spend only within the limits and (in plan_first) only after you approve the plan.")
        .group("automation")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(plan_add, apply_add)?;

    registry
        .define::<UpdateAutomationArgs>("automation.update", "Change an automation")
        .description("Changes an automation's name, schedule, mode or limits. Recomputes the next run from the new schedule.")
        .group("automation")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Update automation {}", a.id))),
            |ctx, a| {
                let mut row = ctx.store.get_automation(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no automation `{}`", a.id)))?;
                if let Some(n) = &a.name {
                    row["name"] = json!(n);
                }
                if let Some(s) = &a.spec {
                    automations_spec(s)?;
                    row["spec"] = json!(s.trim());
                    row["next_run_at"] = json!(troupe_core::automation::next_due(s, chrono::Local::now()).map_err(TroupeError::invalid)?);
                }
                if let Some(m) = &a.mode {
                    row["mode"] = json!(troupe_core::automation::Mode::parse(Some(m)).map_err(TroupeError::invalid)?.as_str());
                }
                if let Some(n) = a.max_runs_per_day {
                    row["max_runs_per_day"] = json!(n.clamp(1, 50));
                }
                if let Some(b) = a.budget_usd {
                    row["budget_usd"] = json!(b.max(0.0));
                }
                if let Some(n) = a.max_failures {
                    row["max_failures"] = json!(n.clamp(1, 20));
                }
                if let Some(v) = &a.visual_mode {
                    row["visual_mode"] = json!(visual_mode(v)?);
                }
                ctx.store.upsert_automation(&row)?;
                Ok(Outcome::with_data(format!("automation `{}` updated", a.id), row))
            },
        )?;

    registry
        .define::<EnableArgs>("automation.enable", "Pause or resume an automation")
        .description("Pauses or resumes an automation. Resuming recomputes the next run so a paused automation does not fire a stale occurrence.")
        .group("automation")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("{} automation {}", if a.enabled { "Resume" } else { "Pause" }, a.id))),
            |ctx, a| {
                let mut row = ctx.store.get_automation(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no automation `{}`", a.id)))?;
                row["enabled"] = json!(a.enabled);
                if a.enabled {
                    let next = troupe_core::automation::next_due(row["spec"].as_str().unwrap_or("daily 09:00"), chrono::Local::now()).map_err(TroupeError::invalid)?;
                    row["next_run_at"] = json!(next);
                    row["failures"] = json!(0);
                    row["last_error"] = json!(null);
                }
                ctx.store.upsert_automation(&row)?;
                Ok(Outcome::with_data(format!("automation `{}` {}", a.id, if a.enabled { "resumed" } else { "paused" }), row))
            },
        )?;

    registry
        .define::<IdArgs>("automation.remove", "Remove an automation")
        .description("Deletes an automation. Work it already started and its plan approvals are kept.")
        .group("automation")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Remove automation {}", a.id))),
            |ctx, a| {
                if ctx.store.delete_automation(&a.id)? {
                    Ok(Outcome::with_data(format!("automation `{}` removed", a.id), json!({"id": a.id})))
                } else {
                    Err(TroupeError::not_found(format!("no automation `{}`", a.id)))
                }
            },
        )?;

    registry
        .define::<RunNowArgs>("automation.run_now", "Run an automation once, now")
        .description("Runs one automation tick now instead of waiting for its clock: the director plans the next piece of work and either queues it for your approval (plan_first) or runs it (go). The same limits apply unless respect_limits is false.")
        .group("automation")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Run automation {}", a.id)).step("The director plans the next piece of work; media spend still needs approval or the go mode")),
            |ctx, a| {
                let row = ctx.store.get_automation(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no automation `{}`", a.id)))?;
                let out = run_one(ctx, &row, a.respect_limits.unwrap_or(true))?;
                Ok(Outcome::with_data(out["summary"].as_str().unwrap_or("ran").to_string(), out))
            },
        )?;

    registry
        .define::<TickArgs>("automation.tick", "Run every automation that is due")
        .description("Checks every enabled automation whose next run is due and starts it, applying the limits. The server and the CLI call this on a timer; agents can call it too (agent-safe, idempotent). Returns what ran and what was skipped.")
        .group("automation")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Run due automations")),
            |ctx, _| {
                let started = tick(ctx)?;
                let n = started.len();
                Ok(Outcome::with_data(format!("{n} automation(s) ran"), json!({"ran": started})))
            },
        )?;

    Ok(())
}

fn automations_spec(spec: &str) -> Result<()> {
    troupe_core::automation::parse_spec(spec).map(|_| ()).map_err(TroupeError::invalid)
}

fn visual_mode(v: &str) -> Result<String> {
    match v.trim() {
        "video" => Ok("video".into()),
        "image" => Ok("image".into()),
        other => Err(TroupeError::invalid(format!("visual_mode must be `video` or `image`, got `{other}`"))),
    }
}

fn plan_add(_: &Ctx, a: &AddAutomationArgs) -> Result<Plan> {
    automations_spec(&a.spec)?;
    if let Some(m) = &a.mode {
        troupe_core::automation::Mode::parse(Some(m)).map_err(TroupeError::invalid)?;
    }
    Ok(Plan::new(format!("Put project `{}` on automation ({})", a.project, a.spec.trim()))
        .step("Save the automation; the next run is computed from the schedule")
        .step(if a.mode.as_deref() == Some("go") { "Mode go: the director proceeds within the limits; you are told what ran" } else { "Mode plan_first: each run stops at a plan for you to approve" })
        .step(format!("Limits: {} run(s) per day, ${:.2} budget, pause after {} failure(s)", a.max_runs_per_day.unwrap_or(3), a.budget_usd.unwrap_or(0.0), a.max_failures.unwrap_or(2))))
}

fn apply_add(ctx: &Ctx, a: &AddAutomationArgs) -> Result<Outcome> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    automations_spec(&a.spec)?;
    let mode = troupe_core::automation::Mode::parse(a.mode.as_deref()).map_err(TroupeError::invalid)?;
    if mode == troupe_core::automation::Mode::Go {
        match a.budget_usd {
            None => return Err(TroupeError::invalid(
                "go mode spends on a schedule without approval, so it needs a positive budget_usd: the cap on this automation's spend (a dollar ceiling across all its runs; the limit is the smaller of budget_usd and the $2/day ceiling). Use plan_first if you want to approve each run",
            )),
            Some(b) if b <= 0.0 => return Err(TroupeError::invalid(
                "go mode needs a positive budget_usd (a dollar ceiling, not 0); use plan_first if you want to approve each run",
            )),
            _ => {}
        }
    }
    let vm = visual_mode(a.visual_mode.as_deref().unwrap_or("video"))?;
    let id = format!("auto_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let now = chrono::Local::now();
    let next = troupe_core::automation::next_due(&a.spec, now).map_err(TroupeError::invalid)?;
    let title = ctx.store.get_project(&a.project)?.and_then(|p| p.get("title").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| a.project.clone());
    let row = json!({
        "id": id,
        "project_id": a.project,
        "name": a.name.clone().unwrap_or_else(|| format!("{title} · {}", a.spec.trim())),
        "spec": a.spec.trim(),
        "mode": mode.as_str(),
        "enabled": !a.paused.unwrap_or(false),
        "max_runs_per_day": a.max_runs_per_day.unwrap_or(3).clamp(1, 50),
        "budget_usd": a.budget_usd,
        "max_failures": a.max_failures.unwrap_or(2).clamp(1, 20),
        "visual_mode": vm,
        "next_run_at": if a.paused.unwrap_or(false) { Value::Null } else { json!(next) },
        "failures": 0,
        "created_at": troupe_core::now(),
    });
    ctx.store.upsert_automation(&row)?;
    Ok(Outcome::with_data(
        format!("automation `{}` on `{}` ({}, {} mode), next run {}", id, a.project, a.spec.trim(), mode.as_str(), if a.paused.unwrap_or(false) { "paused".to_string() } else { next.clone() }),
        row,
    ))
}

/// What the director sees the project needs next.
fn next_task(ctx: &Ctx, project_id: &str) -> Result<Value> {
    let episodes = ctx.store.list_episodes(project_id)?;
    if episodes.is_empty() {
        return Ok(json!({"task": "plan", "why": "the project has no episodes yet; the team plans the series from the brief"}));
    }
    for ep in &episodes {
        let ep_id = ep.get("id").and_then(Value::as_str).unwrap_or("");
        let state = ep.get("state").and_then(Value::as_str).unwrap_or("planned");
        if state != "rendered" {
            let has_shots = !ctx.store.list_scenes(ep_id)?.iter().all(|sc| ctx.store.list_shots(sc.get("id").and_then(Value::as_str).unwrap_or("")).map(|s| s.is_empty()).unwrap_or(true));
            return Ok(json!({
                "task": if state == "produced" { "render" } else { "produce" },
                "episode": ep_id,
                "title": ep.get("title"),
                "state": state,
                "why": if state == "produced" { "shots and dialogue are produced; the episode needs its render" } else if has_shots { "the next episode is planned; shots and dialogue are not made yet" } else { "the episode has no shots yet" },
            }));
        }
    }
    // Everything rendered: propose the next episode for the series.
    let next_seq = episodes.len() as i64 + 1;
    let last_title = episodes.last().and_then(|e| e.get("title").and_then(Value::as_str)).unwrap_or("").to_string();
    Ok(json!({"task": "next_episode", "seq": next_seq, "after": last_title, "why": "every planned episode is rendered; the team writes the next episode continuing the story"}))
}

/// Estimate media spend for the next task (rough, honest: the plan says what is known).
fn estimate(ctx: &Ctx, project_id: &str, task: &str, mode: &str) -> f64 {
    let per_shot = if mode == "image" { 0.05 } else { 0.25 };
    match task {
        "plan" | "next_episode" => 0.05,
        _ => {
            let mut shots = 0usize;
            for ep in ctx.store.list_episodes(project_id).unwrap_or_default() {
                if ep.get("id").and_then(Value::as_str) == None {
                    continue;
                }
                let state = ep.get("state").and_then(Value::as_str).unwrap_or("");
                if state == "rendered" {
                    continue;
                }
                for sc in ctx.store.list_scenes(ep.get("id").and_then(Value::as_str).unwrap_or("")).unwrap_or_default() {
                    shots += ctx.store.list_shots(sc.get("id").and_then(Value::as_str).unwrap_or("")).unwrap_or_default().len();
                }
                break;
            }
            shots.max(1) as f64 * per_shot + 0.02
        }
    }
}

/// The most one `go` automation may spend in a UTC day, whatever its budget
/// says: unattended spend stops here even if budget_usd is larger.
pub const GO_DAILY_CEILING_USD: f64 = 2.0;

fn since_midnight_utc() -> String {
    let now = chrono::Utc::now();
    let date = now.date_naive();
    chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(date.and_hms_opt(0, 0, 0).unwrap(), chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Run one automation row now (a single tick for it). Returns a report.
pub fn run_one(ctx: &Ctx, row: &Value, respect_limits: bool) -> Result<Value> {
    let id = row["id"].as_str().unwrap_or("");
    let project_id = row["project_id"].as_str().unwrap_or("");
    let mode = row["mode"].as_str().unwrap_or("plan_first");
    let vm = row["visual_mode"].as_str().unwrap_or("video");
    let next_spec = row["spec"].as_str().unwrap_or("daily 09:00");
    let next_run = troupe_core::automation::next_due(next_spec, chrono::Local::now()).map_err(TroupeError::invalid)?;
    let skip = |why: &str| -> Result<Value> {
        ctx.store.record_automation_attempt(id, None, Some(why), Some(&next_run), false)?;
        Ok(json!({"automation": id, "skipped": true, "why": why, "next_run_at": next_run}))
    };
    if respect_limits {
        // 1. The previous run automation started must not still be going.
        if let Some(last) = row.get("last_run_id").and_then(Value::as_str) {
            if let Some(run) = ctx.store.get_run(last)? {
                if matches!(run.state.as_str(), "active" | "video_pending" | "planning" | "producing") {
                    return skip("the previous run is still going");
                }
            }
        }
        // 2. Daily limit.
        let max_per_day = row.get("max_runs_per_day").and_then(Value::as_i64).unwrap_or(3);
        let today = ctx.store.count_automation_runs_since(id, &since_midnight_utc())?;
        if today >= max_per_day {
            return skip(&format!("daily limit reached ({today} of {max_per_day} runs today)"));
        }
        // 3. Failure pause.
        let failures = row.get("failures").and_then(Value::as_i64).unwrap_or(0);
        let max_fail = row.get("max_failures").and_then(Value::as_i64).unwrap_or(2);
        if failures >= max_fail {
            ctx.store.set_automation_enabled(id, false)?;
            return skip(&format!("paused after {failures} consecutive failure(s)"));
        }
    }
    let project = ctx.store.get_project(project_id)?.ok_or_else(|| TroupeError::not_found(format!("no project `{project_id}` for automation `{id}`")))?;
    let task = next_task(ctx, project_id)?;
    let task_kind = task["task"].as_str().unwrap_or("plan");
    let est = estimate(ctx, project_id, task_kind, vm);
    // 4. Budget: the automation's budget, else the settings cap.
    // A per-automation budget counts only this automation's own runs; without
    // one, the settings cap counts all spend. Either one can block the run.
    let settings_cap = ctx.settings.budget_cap_usd;
    let total_spent = ctx.store.spend_total(None).unwrap_or(0.0);
    if respect_limits && settings_cap > 0.0 && total_spent + est > settings_cap {
        return skip(&format!("budget: spent ${total_spent:.2} of the ${settings_cap:.2} settings cap; next task estimates ${est:.2}"));
    }
    let auto_budget = row.get("budget_usd").and_then(Value::as_f64).filter(|b| *b > 0.0);
    // Go mode spends with nobody watching, so it also has an absolute ceiling
    // per automation per UTC day: the smaller of its budget and $2.
    if respect_limits && mode == "go" {
        let today_spent = ctx.store.spend_for_automation_since(id, &since_midnight_utc()).unwrap_or(0.0);
        let day_cap = auto_budget.map(|b| b.min(GO_DAILY_CEILING_USD)).unwrap_or(GO_DAILY_CEILING_USD);
        if today_spent + est > day_cap {
            return skip(&format!("budget: go mode spent ${today_spent:.2} of its ${day_cap:.2} daily ceiling for this automation; next task estimates ${est:.2}"));
        }
    }
    let auto_spent = ctx.store.spend_for_automation(id).unwrap_or(0.0);
    let budget = auto_budget.unwrap_or(settings_cap);
    let spent = if auto_budget.is_some() { auto_spent } else { total_spent };
    if let Some(b) = auto_budget {
        if respect_limits && auto_spent + est > b {
            return skip(&format!("budget: this automation spent ${auto_spent:.2} of its ${b:.2} budget; next task estimates ${est:.2}"));
        }
    }

    let run_id = format!("autorun_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let mode_tag = format!("automation:{id}");
    ctx.store.create_run(&run_id, &format!("{} · {} ({})", project.get("title").and_then(Value::as_str).unwrap_or(project_id), task_kind, next_spec), &mode_tag)?;
    let _ = ctx.store.set_run_meta(&run_id, &json!({"automation": id, "project": project_id, "task": task, "mode": mode, "visual_mode": vm, "estimated_usd": est}));

    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    troupe_edit::register(&mut inner)?;
    crate::register(&mut inner)?;
    let dctx = Ctx { actor: Actor::agent("director"), surface: Surface::Agent, run_id: Some(run_id.clone()), ..ctx.clone() };

    // plan_first never calls a provider here: the person's approval of the
    // queued production.produce is what lets the director start (and plan
    // first when the project has no episodes yet).
    let plan_report = json!({"next": task, "kind": task_kind, "estimated_usd": est});
    let task_label = match task_kind {
        "plan" => "Plan the series".to_string(),
        "produce" | "render" => format!("{} episode {}", if task_kind == "render" { "Render" } else { "Produce" }, task["title"].as_str().unwrap_or("")),
        "next_episode" => format!("Write episode {}", task["seq"].as_i64().unwrap_or(0)),
        _ => task_kind.to_string(),
    };

    if mode == "plan_first" && respect_limits {
        // One pending plan per automation: a queued plan that is still
        // unapproved when the next tick is due is replaced, so approvals do
        // not pile up for work the director no longer needs.
        let superseded = ctx.store.supersede_automation_approvals(project_id, &run_id)?;
        // Queue a plan approval: the person approves and the produce step runs.
        let r = inner.dispatch(
            &dctx,
            &InvokeRequest::new("production.produce").args(json!({"project": project_id, "episode": task.get("episode").cloned().unwrap_or(Value::Null), "mode": vm, "budget_usd": budget})),
            Approval::NotRequired,
        );
        let token = match r {
            Err(TroupeError::ApprovalRequired { token, .. }) => token,
            Err(e) => return Err(e),
            Ok(_) => None,
        };
        ctx.store.set_run_state(&run_id, "needs_approval")?;
        ctx.store.record_automation_attempt(id, Some(&run_id), Some(&format!("waiting for approval: {task_label}")), Some(&next_run), false)?;
        return Ok(json!({
            "automation": id, "run_id": run_id, "task": task, "task_label": task_label, "mode": mode, "estimated_usd": est,
            "state": "waiting_for_approval", "approval_token": token, "plan": plan_report, "superseded_approvals": superseded,
            "summary": format!("{task_label}: plan ready for your approval"),
            "next_run_at": next_run,
        }));
    }

    // Go mode (or an explicit run without limits): the director proceeds within the limits.
    let produce = inner_call_for_team(
        &inner,
        &dctx,
        "production.produce",
        json!({"project": project_id, "episode": task.get("episode").cloned().unwrap_or(Value::Null), "mode": vm, "budget_usd": budget}),
    );
    match produce {
        Ok(out) => {
            ctx.store.set_run_state(&run_id, "produced")?;
            ctx.store.record_automation_attempt(id, Some(&run_id), Some(&format!("{task_label}: produced")), Some(&next_run), false)?;
            Ok(json!({"automation": id, "run_id": run_id, "task": task, "task_label": task_label, "mode": mode, "state": "produced", "planned": plan_report, "produced": out, "summary": format!("{task_label}: done"), "next_run_at": next_run}))
        }
        Err(e) => {
            ctx.store.set_run_state(&run_id, "failed")?;
            // A failure increments the counter and, at max_failures, pauses
            // the automation right away (not at the next tick). The run is
            // marked failed with the error in the same update.
            let paused = ctx.store.record_automation_failure(id, Some(&run_id), &e.to_string(), Some(&next_run))?;
            Ok(failed_report(id, &run_id, &task, &task_label, &e, &next_run, paused))
        }
    }
}

/// The report of an automation run that failed. `paused` is true when this
/// failure reached the automation's max_failures and disabled it.
fn failed_report(id: &str, run_id: &str, task: &Value, task_label: &str, e: &TroupeError, next_run: &str, paused: bool) -> Value {
    json!({
        "automation": id, "run_id": run_id, "task": task, "task_label": task_label,
        "state": "failed", "error": e.to_string(), "paused": paused,
        "summary": format!("{task_label} failed: {e}"), "next_run_at": next_run,
    })
}

/// Run every automation that is due. Returns the report of each one.
pub fn tick(ctx: &Ctx) -> Result<Vec<Value>> {
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let due = ctx.store.due_automations(&now)?;
    let mut out = Vec::new();
    for row in due {
        let id = row["id"].as_str().unwrap_or("").to_string();
        match run_one(ctx, &row, true) {
            Ok(report) => out.push(report),
            Err(e) => {
                let next = row.get("spec").and_then(Value::as_str).and_then(|s| troupe_core::automation::next_due(s, chrono::Local::now()).ok());
                let paused = ctx.store.record_automation_failure(&id, None, &e.to_string(), next.as_deref()).unwrap_or(false);
                out.push(json!({"automation": id, "state": "failed", "error": e.to_string(), "paused": paused}));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_run_is_reported_with_whether_it_paused_the_automation() {
        let r = failed_report("a1", "autorun_1", &json!({"task": "produce"}), "Produce episode 1", &TroupeError::provider("boom"), "2026-01-02T09:00:00Z", true);
        assert_eq!(r["state"], "failed");
        assert_eq!(r["paused"], true);
        assert!(r["error"].as_str().unwrap().contains("boom"), "{r}");
        assert!(r["summary"].as_str().unwrap().contains("Produce episode 1 failed"));
    }
}
