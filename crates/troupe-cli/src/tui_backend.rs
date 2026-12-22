//! The TUI's backend: the same registry, called as a human at the CLI.

use serde_json::{json, Value};

use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Registry, Surface};
use troupe_tui::Backend;

pub struct CliBackend {
    pub ctx: Ctx,
    pub registry: Registry,
}

impl CliBackend {
    fn call(&self, id: &str, args: Value, approval: Approval) -> Result<Value, String> {
        let mut ctx = self.ctx.clone();
        ctx.actor = Actor::human(Surface::Cli);
        ctx.surface = Surface::Cli;
        self.registry
            .dispatch(&ctx, &InvokeRequest::new(id).args(args), approval)
            .map(|r| r.to_json())
            .map_err(|e| e.to_string())
    }
}

impl Backend for CliBackend {
    fn list(&mut self, view: troupe_tui::state::View) -> Value {
        let data = |r: Result<Value, String>| r.ok().and_then(|v| v.get("outcome").cloned()).and_then(|o| o.get("data").cloned()).unwrap_or(json!({}));
        match view {
            troupe_tui::state::View::Personas => data(self.call("persona.list", json!({}), Approval::NotRequired)),
            troupe_tui::state::View::Skills => data(self.call("skills.list", json!({}), Approval::NotRequired)),
            troupe_tui::state::View::Reels => {
                let runs: Vec<Value> = self
                    .ctx
                    .store
                    .list_runs(50)
                    .unwrap_or_default()
                    .iter()
                    .map(|r| json!({"id": r.id, "state": r.state, "cost_usd": r.cost_usd, "goal": r.goal}))
                    .collect();
                json!({"runs": runs})
            }
            troupe_tui::state::View::Approvals => {
                let list: Vec<Value> = self
                    .ctx
                    .store
                    .list_approvals(None)
                    .unwrap_or_default()
                    .iter()
                    .map(|a| json!({"token": a.token, "capability": a.capability, "state": a.state, "plan": a.plan}))
                    .collect();
                json!({"approvals": list})
            }
            _ => json!({}),
        }
    }

    fn approve(&mut self, token: &str) -> Result<Value, String> {
        let mut ctx = self.ctx.clone();
        ctx.actor = Actor::human(Surface::Cli);
        ctx.surface = Surface::Cli;
        self.registry.approve(&ctx, token).map(|r| r.to_json()).map_err(|e| e.to_string())
    }

    fn deny(&mut self, token: &str) -> Result<(), String> {
        let mut ctx = self.ctx.clone();
        ctx.actor = Actor::human(Surface::Cli);
        ctx.surface = Surface::Cli;
        self.registry.deny(&ctx, token).map_err(|e| e.to_string())
    }

    fn ledger(&mut self) -> (f64, f64) {
        (self.ctx.store.spend_total(None).unwrap_or(0.0), self.ctx.settings.budget_cap_usd)
    }
}
