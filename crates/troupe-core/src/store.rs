//! The durable store: one SQLite file holding the audit trail, runs, the
//! spend ledger, personas, approvals and external MCP server definitions.
//!
//! The schema is versioned and migrated on open. `open_in_memory` gives tests
//! the same schema with no file, so policy tests can drive the real dispatcher
//! and assert on rows.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::error::Result;

pub const SCHEMA_VERSION: i64 = 6;

pub struct Store {
    conn: Mutex<Connection>,
}

/// One row of the audit trail: what was asked, by whom, from where, and what
/// happened. A refusal is a fact worth keeping and is recorded like any other.
#[derive(Debug, Clone)]
pub struct AuditRecord {
    pub at: String,
    pub actor: String,
    pub surface: String,
    pub capability: String,
    pub tier: String,
    pub effect: String,
    pub dry_run: bool,
    pub outcome: String,
    pub error_code: Option<String>,
    pub duration_ms: i64,
    pub args: Value,
    pub result: Value,
    pub run_id: Option<String>,
}

/// A run: the unit of work shared by the CLI, the MCP surface and a campaign.
#[derive(Debug, Clone)]
pub struct RunRow {
    pub id: String,
    pub goal: String,
    pub mode: String,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
    pub cost_usd: f64,
    pub meta: Value,
}

/// One row of the spend ledger for a generated asset or provider call.
#[derive(Debug, Clone)]
pub struct SpendRow {
    pub id: String,
    pub run_id: Option<String>,
    pub capability: String,
    pub model: String,
    pub provider: String,
    pub kind: String,
    pub estimated_usd: f64,
    pub actual_usd: Option<f64>,
    pub job_id: Option<String>,
    pub status: String,
    pub output: Option<String>,
    pub created_at: String,
}

/// A pending or decided approval. The token is single-use; the stored record
/// of the invocation is what replays, never arguments the client sends back.
#[derive(Debug, Clone)]
pub struct ApprovalRow {
    pub token: String,
    pub capability: String,
    pub args: Value,
    pub actor: String,
    pub surface: String,
    pub plan: Value,
    pub state: String,
    pub created_at: String,
    pub decided_at: Option<String>,
    pub result: Option<Value>,
    pub idempotency_key: Option<String>,
}

impl Store {
    /// Open the store at a path and migrate it.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let store = Self { conn: Mutex::new(conn) };
        store.configure();
        store.migrate()?;
        Ok(store)
    }

    /// Open an in-memory store with the same schema.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn: Mutex::new(conn) };
        store.configure();
        store.migrate()?;
        Ok(store)
    }

    fn configure(&self) {
        let conn = self.conn.lock().expect("store lock");
        let _ = conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        );
    }

    /// Create the schema, recording its version in `PRAGMA user_version`.
    pub fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version >= SCHEMA_VERSION {
            return Ok(());
        }
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS audit (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                at TEXT NOT NULL,
                actor TEXT NOT NULL,
                surface TEXT NOT NULL,
                capability TEXT NOT NULL,
                tier TEXT NOT NULL,
                effect TEXT NOT NULL,
                dry_run INTEGER NOT NULL DEFAULT 0,
                outcome TEXT NOT NULL,
                error_code TEXT,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                args TEXT NOT NULL DEFAULT '{}',
                result TEXT NOT NULL DEFAULT 'null',
                run_id TEXT
            );

            CREATE TABLE IF NOT EXISTS runs (
                id TEXT PRIMARY KEY,
                goal TEXT NOT NULL,
                mode TEXT NOT NULL,
                state TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                cost_usd REAL NOT NULL DEFAULT 0,
                meta TEXT NOT NULL DEFAULT '{}'
            );

            CREATE TABLE IF NOT EXISTS spend (
                id TEXT PRIMARY KEY,
                run_id TEXT,
                capability TEXT NOT NULL,
                model TEXT NOT NULL,
                provider TEXT NOT NULL,
                kind TEXT NOT NULL,
                estimated_usd REAL NOT NULL DEFAULT 0,
                actual_usd REAL,
                job_id TEXT,
                status TEXT NOT NULL,
                output TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS approvals (
                token TEXT PRIMARY KEY,
                capability TEXT NOT NULL,
                args TEXT NOT NULL,
                actor TEXT NOT NULL,
                surface TEXT NOT NULL,
                plan TEXT NOT NULL,
                state TEXT NOT NULL,
                created_at TEXT NOT NULL,
                decided_at TEXT,
                result TEXT,
                idempotency_key TEXT
            );

            CREATE TABLE IF NOT EXISTS personas (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                handle TEXT,
                status TEXT NOT NULL DEFAULT 'draft',
                identity TEXT NOT NULL DEFAULT '{}',
                voice TEXT NOT NULL DEFAULT '{}',
                brand_kit TEXT NOT NULL DEFAULT '{}',
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS assets (
                id TEXT PRIMARY KEY,
                persona_id TEXT,
                run_id TEXT,
                kind TEXT NOT NULL,
                path TEXT,
                url TEXT,
                model TEXT,
                prompt TEXT,
                job_id TEXT,
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                FOREIGN KEY (persona_id) REFERENCES personas(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS mcp_servers (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                transport TEXT NOT NULL,
                command TEXT,
                args TEXT NOT NULL DEFAULT '[]',
                url TEXT,
                cwd TEXT,
                env_path TEXT,
                timeout_seconds INTEGER NOT NULL DEFAULT 120,
                trust TEXT NOT NULL DEFAULT 'ask',
                enabled INTEGER NOT NULL DEFAULT 1,
                last_error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS idempotency (
                key TEXT NOT NULL,
                capability TEXT NOT NULL,
                args_hash TEXT NOT NULL,
                result TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (key, capability)
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            -- Projects: a long-running production (a campaign, a series, a microdrama).
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'ugc',
                brief TEXT NOT NULL DEFAULT '',
                state TEXT NOT NULL DEFAULT 'draft',
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            -- An episode is one deliverable of a project (an episode of a series, or a single reel).
            CREATE TABLE IF NOT EXISTS episodes (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                seq INTEGER NOT NULL DEFAULT 1,
                title TEXT NOT NULL,
                brief TEXT NOT NULL DEFAULT '',
                state TEXT NOT NULL DEFAULT 'draft',
                run_id TEXT,
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
            );

            -- A scene belongs to an episode: a location/time/action unit.
            CREATE TABLE IF NOT EXISTS scenes (
                id TEXT PRIMARY KEY,
                episode_id TEXT NOT NULL,
                seq INTEGER NOT NULL DEFAULT 1,
                title TEXT NOT NULL DEFAULT '',
                setting TEXT NOT NULL DEFAULT '',
                action TEXT NOT NULL DEFAULT '',
                dialogue TEXT NOT NULL DEFAULT '',
                persona_id TEXT,
                state TEXT NOT NULL DEFAULT 'draft',
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                FOREIGN KEY (episode_id) REFERENCES episodes(id) ON DELETE CASCADE
            );

            -- A shot is one generated clip/still for a scene.
            CREATE TABLE IF NOT EXISTS shots (
                id TEXT PRIMARY KEY,
                scene_id TEXT NOT NULL,
                seq INTEGER NOT NULL DEFAULT 1,
                prompt TEXT NOT NULL DEFAULT '',
                duration INTEGER NOT NULL DEFAULT 5,
                state TEXT NOT NULL DEFAULT 'draft',
                job_id TEXT,
                asset_path TEXT,
                meta TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                FOREIGN KEY (scene_id) REFERENCES scenes(id) ON DELETE CASCADE
            );

            -- Indexes for the queries every surface runs on each page load.
            CREATE INDEX IF NOT EXISTS ix_assets_run ON assets(run_id);
            CREATE INDEX IF NOT EXISTS ix_assets_persona ON assets(persona_id);
            CREATE INDEX IF NOT EXISTS ix_assets_created ON assets(created_at);
            CREATE INDEX IF NOT EXISTS ix_spend_run ON spend(run_id);
            CREATE INDEX IF NOT EXISTS ix_spend_job ON spend(job_id);
            CREATE INDEX IF NOT EXISTS ix_approvals_state ON approvals(state);
            CREATE INDEX IF NOT EXISTS ix_audit_capability ON audit(capability);
            CREATE INDEX IF NOT EXISTS ix_runs_created ON runs(created_at);
            CREATE INDEX IF NOT EXISTS ix_projects_updated ON projects(updated_at);
            CREATE INDEX IF NOT EXISTS ix_episodes_project ON episodes(project_id, seq);
            CREATE INDEX IF NOT EXISTS ix_scenes_episode ON scenes(episode_id, seq);
            CREATE INDEX IF NOT EXISTS ix_shots_scene ON shots(scene_id, seq);
            CREATE TABLE IF NOT EXISTS automations (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                name TEXT NOT NULL,
                spec TEXT NOT NULL,
                mode TEXT NOT NULL DEFAULT 'plan_first',
                enabled INTEGER NOT NULL DEFAULT 1,
                max_runs_per_day INTEGER NOT NULL DEFAULT 3,
                budget_usd REAL,
                max_failures INTEGER NOT NULL DEFAULT 2,
                next_run_at TEXT,
                last_run_id TEXT,
                last_result TEXT,
                last_error TEXT,
                failures INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS ix_automations_next ON automations(enabled, next_run_at);
            CREATE TABLE IF NOT EXISTS scheduled_posts (
                id TEXT PRIMARY KEY,
                platform TEXT NOT NULL,
                account_id TEXT,
                account_label TEXT,
                file TEXT NOT NULL,
                caption TEXT NOT NULL DEFAULT '',
                visibility TEXT NOT NULL DEFAULT 'public',
                publish_at TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'scheduled',
                post_id TEXT,
                post_url TEXT,
                error TEXT,
                run_id TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                view_count INTEGER,
                like_count INTEGER
            );
            CREATE INDEX IF NOT EXISTS ix_scheduled_posts_due ON scheduled_posts(status, publish_at);
            "#,
        )?;
        // Approvals gained an idempotency_key column after 0.1.0; add it to
        // databases created before, so queued approvals keep their retry key.
        {
            let mut stmt = conn.prepare("PRAGMA table_info(approvals)")?;
            let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
            let mut has = false;
            for c in cols {
                if c? == "idempotency_key" { has = true; break; }
            }
            drop(stmt);
            if !has {
                conn.execute("ALTER TABLE approvals ADD COLUMN idempotency_key TEXT", [])?;
            }
        }
        {
            let mut stmt = conn.prepare("PRAGMA table_info(scheduled_posts)")?;
            let cols: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.filter_map(|c| c.ok()).collect();
            drop(stmt);
            if !cols.iter().any(|c| c == "view_count") {
                conn.execute("ALTER TABLE scheduled_posts ADD COLUMN view_count INTEGER", [])?;
            }
            if !cols.iter().any(|c| c == "like_count") {
                conn.execute("ALTER TABLE scheduled_posts ADD COLUMN like_count INTEGER", [])?;
            }
        }
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    }

    // ---- audit -----------------------------------------------------------

    pub fn insert_audit(&self, r: &AuditRecord) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO audit (at, actor, surface, capability, tier, effect, dry_run, outcome, error_code, duration_ms, args, result, run_id)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                r.at,
                r.actor,
                r.surface,
                r.capability,
                r.tier,
                r.effect,
                r.dry_run as i32,
                r.outcome,
                r.error_code,
                r.duration_ms,
                r.args.to_string(),
                r.result.to_string(),
                r.run_id,
            ],
        )?;
        Ok(())
    }

    pub fn recent_audit(&self, limit: usize) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(
            "SELECT at, actor, surface, capability, tier, outcome, error_code, duration_ms, args, result
             FROM audit ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |row| {
            Ok(serde_json::json!({
                "at": row.get::<_, String>(0)?,
                "actor": row.get::<_, String>(1)?,
                "surface": row.get::<_, String>(2)?,
                "capability": row.get::<_, String>(3)?,
                "tier": row.get::<_, String>(4)?,
                "outcome": row.get::<_, String>(5)?,
                "error_code": row.get::<_, Option<String>>(6)?,
                "duration_ms": row.get::<_, i64>(7)?,
                "args": row.get::<_, String>(8)?,
                "result": row.get::<_, String>(9)?,
            }))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- runs ------------------------------------------------------------

    pub fn create_run(&self, id: &str, goal: &str, mode: &str) -> Result<()> {
        let now = now();
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO runs (id, goal, mode, state, created_at, updated_at, cost_usd, meta)
             VALUES (?1, ?2, ?3, 'active', ?4, ?4, 0, '{}')",
            params![id, goal, mode, now],
        )?;
        Ok(())
    }

    pub fn get_run(&self, id: &str) -> Result<Option<RunRow>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT id, goal, mode, state, created_at, updated_at, cost_usd, meta FROM runs WHERE id = ?1",
                [id],
                |r| {
                    Ok(RunRow {
                        id: r.get(0)?,
                        goal: r.get(1)?,
                        mode: r.get(2)?,
                        state: r.get(3)?,
                        created_at: r.get(4)?,
                        updated_at: r.get(5)?,
                        cost_usd: r.get(6)?,
                        meta: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_runs(&self, limit: usize) -> Result<Vec<RunRow>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(
            "SELECT id, goal, mode, state, created_at, updated_at, cost_usd, meta
             FROM runs ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            Ok(RunRow {
                id: r.get(0)?,
                goal: r.get(1)?,
                mode: r.get(2)?,
                state: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                cost_usd: r.get(6)?,
                meta: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_run_state(&self, id: &str, state: &str) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "UPDATE runs SET state = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, state, now()],
        )?;
        Ok(())
    }

    /// Merge keys into a run's meta JSON object.
    pub fn set_run_meta(&self, id: &str, patch: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        let current: Option<String> = conn
            .query_row("SELECT meta FROM runs WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let mut meta: Value = current.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
        if let (Some(obj), Some(patch_obj)) = (meta.as_object_mut(), patch.as_object()) {
            for (k, v) in patch_obj {
                obj.insert(k.clone(), v.clone());
            }
        }
        conn.execute(
            "UPDATE runs SET meta = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, meta.to_string(), now()],
        )?;
        Ok(())
    }

    pub fn add_run_cost(&self, id: &str, usd: f64) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "UPDATE runs SET cost_usd = cost_usd + ?2, updated_at = ?3 WHERE id = ?1",
            params![id, usd, now()],
        )?;
        Ok(())
    }

    // ---- spend ledger ----------------------------------------------------

    pub fn insert_spend(&self, s: &SpendRow) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO spend (id, run_id, capability, model, provider, kind, estimated_usd, actual_usd, job_id, status, output, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                s.id,
                s.run_id,
                s.capability,
                s.model,
                s.provider,
                s.kind,
                s.estimated_usd,
                s.actual_usd,
                s.job_id,
                s.status,
                s.output,
                s.created_at
            ],
        )?;
        Ok(())
    }

    pub fn update_spend(
        &self,
        id: &str,
        status: &str,
        actual_usd: Option<f64>,
        output: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "UPDATE spend SET status = ?2, actual_usd = ?3, output = ?4 WHERE id = ?1",
            params![id, status, actual_usd, output],
        )?;
        Ok(())
    }

    pub fn get_spend_by_job(&self, job_id: &str) -> Result<Option<SpendRow>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT id, run_id, capability, model, provider, kind, estimated_usd, actual_usd, job_id, status, output, created_at
                 FROM spend WHERE job_id = ?1",
                [job_id],
                spend_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_spend(&self, id: &str) -> Result<Option<SpendRow>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT id, run_id, capability, model, provider, kind, estimated_usd, actual_usd, job_id, status, output, created_at
                 FROM spend WHERE id = ?1",
                [id],
                spend_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_spend(&self, limit: usize) -> Result<Vec<SpendRow>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(
            "SELECT id, run_id, capability, model, provider, kind, estimated_usd, actual_usd, job_id, status, output, created_at
             FROM spend ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], spend_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Total actual spend (falling back to the estimate for in-flight rows) over a period.
    pub fn spend_total(&self, since: Option<&str>) -> Result<f64> {
        let conn = self.conn.lock().expect("store lock");
        let total: f64 = match since {
            Some(s) => conn.query_row(
                "SELECT COALESCE(SUM(COALESCE(actual_usd, estimated_usd)), 0) FROM spend WHERE created_at >= ?1",
                [s],
                |r| r.get(0),
            )?,
            None => conn.query_row(
                "SELECT COALESCE(SUM(COALESCE(actual_usd, estimated_usd)), 0) FROM spend",
                [],
                |r| r.get(0),
            )?,
        };
        Ok(total)
    }

    /// Spend attributed to one automation's runs: sums the spend of runs whose
    /// mode is `automation:<id>`. Used for a per-automation budget so manual
    /// spend elsewhere does not use up the automation's allowance.
    pub fn spend_for_automation(&self, automation_id: &str) -> Result<f64> {
        let conn = self.conn.lock().expect("store lock");
        let mode = format!("automation:{automation_id}");
        let total: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(s.actual_usd, s.estimated_usd)), 0) FROM spend s JOIN runs r ON r.id = s.run_id WHERE r.mode = ?1",
            [mode],
            |r| r.get(0),
        )?;
        Ok(total)
    }

    // ---- automations -----------------------------------------------------

    pub fn upsert_automation(&self, a: &Value) -> Result<()> {
        let now = now();
        let id = a.get("id").and_then(Value::as_str).unwrap_or("");
        if id.is_empty() {
            return Err(crate::TroupeError::invalid("automation needs an id"));
        }
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO automations (id, project_id, name, spec, mode, enabled, max_runs_per_day, budget_usd, max_failures, next_run_at, last_run_id, last_result, last_error, failures, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(id) DO UPDATE SET
               project_id = excluded.project_id, name = excluded.name, spec = excluded.spec, mode = excluded.mode,
               enabled = excluded.enabled, max_runs_per_day = excluded.max_runs_per_day, budget_usd = excluded.budget_usd,
               max_failures = excluded.max_failures, next_run_at = excluded.next_run_at, last_run_id = excluded.last_run_id,
               last_result = excluded.last_result, last_error = excluded.last_error, failures = excluded.failures,
               updated_at = excluded.updated_at",
            params![
                id,
                a.get("project_id").and_then(Value::as_str).unwrap_or(""),
                a.get("name").and_then(Value::as_str).unwrap_or("Automation"),
                a.get("spec").and_then(Value::as_str).unwrap_or("daily 09:00"),
                a.get("mode").and_then(Value::as_str).unwrap_or("plan_first"),
                a.get("enabled").and_then(Value::as_bool).unwrap_or(true) as i64,
                a.get("max_runs_per_day").and_then(Value::as_i64).unwrap_or(3),
                a.get("budget_usd").and_then(Value::as_f64),
                a.get("max_failures").and_then(Value::as_i64).unwrap_or(2),
                a.get("next_run_at").and_then(Value::as_str),
                a.get("last_run_id").and_then(Value::as_str),
                a.get("last_result").and_then(Value::as_str),
                a.get("last_error").and_then(Value::as_str),
                a.get("failures").and_then(Value::as_i64).unwrap_or(0),
                a.get("created_at").and_then(Value::as_str).unwrap_or(&now),
                now,
            ],
        )?;
        Ok(())
    }

    fn automation_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
        Ok(serde_json::json!({
            "id": r.get::<_, String>(0)?,
            "project_id": r.get::<_, String>(1)?,
            "name": r.get::<_, String>(2)?,
            "spec": r.get::<_, String>(3)?,
            "mode": r.get::<_, String>(4)?,
            "enabled": r.get::<_, i64>(5)? != 0,
            "max_runs_per_day": r.get::<_, i64>(6)?,
            "budget_usd": r.get::<_, Option<f64>>(7)?,
            "max_failures": r.get::<_, i64>(8)?,
            "next_run_at": r.get::<_, Option<String>>(9)?,
            "last_run_id": r.get::<_, Option<String>>(10)?,
            "last_result": r.get::<_, Option<String>>(11)?,
            "last_error": r.get::<_, Option<String>>(12)?,
            "failures": r.get::<_, i64>(13)?,
            "created_at": r.get::<_, String>(14)?,
            "updated_at": r.get::<_, String>(15)?,
        }))
    }

    const AUTOMATION_COLS: &'static str = "id, project_id, name, spec, mode, enabled, max_runs_per_day, budget_usd, max_failures, next_run_at, last_run_id, last_result, last_error, failures, created_at, updated_at";

    pub fn get_automation(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(&format!("SELECT {} FROM automations WHERE id = ?1", Self::AUTOMATION_COLS), [id], Self::automation_from_row)
            .optional()?;
        Ok(row)
    }

    pub fn list_automations(&self, project_id: Option<&str>) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut out = Vec::new();
        match project_id {
            Some(pid) => {
                let mut stmt = conn.prepare(&format!("SELECT {} FROM automations WHERE project_id = ?1 ORDER BY created_at", Self::AUTOMATION_COLS))?;
                let rows = stmt.query_map([pid], Self::automation_from_row)?;
                for r in rows {
                    out.push(r?);
                }
            }
            None => {
                let mut stmt = conn.prepare(&format!("SELECT {} FROM automations ORDER BY created_at", Self::AUTOMATION_COLS))?;
                let rows = stmt.query_map([], Self::automation_from_row)?;
                for r in rows {
                    out.push(r?);
                }
            }
        }
        Ok(out)
    }

    /// Enabled automations whose next_run_at is at or before `now` (RFC 3339 UTC).
    pub fn due_automations(&self, now_utc: &str) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(&format!("SELECT {} FROM automations WHERE enabled = 1 AND next_run_at IS NOT NULL AND next_run_at <= ?1 ORDER BY next_run_at", Self::AUTOMATION_COLS))?;
        let rows = stmt.query_map([now_utc], Self::automation_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- scheduled posts ---------------------------------------------------

    const SCHEDULED_POST_COLS: &'static str = "id, platform, account_id, account_label, file, caption, visibility, publish_at, status, post_id, post_url, error, run_id, created_at, updated_at, view_count, like_count";

    fn scheduled_post_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
        Ok(serde_json::json!({
            "id": r.get::<_, String>(0)?,
            "platform": r.get::<_, String>(1)?,
            "account_id": r.get::<_, Option<String>>(2)?,
            "account_label": r.get::<_, Option<String>>(3)?,
            "file": r.get::<_, String>(4)?,
            "caption": r.get::<_, String>(5)?,
            "visibility": r.get::<_, String>(6)?,
            "publish_at": r.get::<_, String>(7)?,
            "status": r.get::<_, String>(8)?,
            "post_id": r.get::<_, Option<String>>(9)?,
            "post_url": r.get::<_, Option<String>>(10)?,
            "error": r.get::<_, Option<String>>(11)?,
            "run_id": r.get::<_, Option<String>>(12)?,
            "created_at": r.get::<_, String>(13)?,
            "updated_at": r.get::<_, String>(14)?,
            "view_count": r.get::<_, Option<i64>>(15)?,
            "like_count": r.get::<_, Option<i64>>(16)?,
        }))
    }

    pub fn upsert_scheduled_post(&self, a: &Value) -> Result<()> {
        let now = now();
        let id = a.get("id").and_then(Value::as_str).unwrap_or("");
        if id.is_empty() {
            return Err(crate::TroupeError::invalid("scheduled post needs an id"));
        }
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO scheduled_posts (id, platform, account_id, account_label, file, caption, visibility, publish_at, status, post_id, post_url, error, run_id, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
             ON CONFLICT(id) DO UPDATE SET
               platform = excluded.platform, account_id = excluded.account_id, account_label = excluded.account_label,
               file = excluded.file, caption = excluded.caption, visibility = excluded.visibility,
               publish_at = excluded.publish_at, status = excluded.status, post_id = excluded.post_id,
               post_url = excluded.post_url, error = excluded.error, run_id = excluded.run_id,
               updated_at = excluded.updated_at",
            params![
                id,
                a.get("platform").and_then(Value::as_str).unwrap_or(""),
                a.get("account_id").and_then(Value::as_str),
                a.get("account_label").and_then(Value::as_str),
                a.get("file").and_then(Value::as_str).unwrap_or(""),
                a.get("caption").and_then(Value::as_str).unwrap_or(""),
                a.get("visibility").and_then(Value::as_str).unwrap_or("public"),
                a.get("publish_at").and_then(Value::as_str).unwrap_or(""),
                a.get("status").and_then(Value::as_str).unwrap_or("scheduled"),
                a.get("post_id").and_then(Value::as_str),
                a.get("post_url").and_then(Value::as_str),
                a.get("error").and_then(Value::as_str),
                a.get("run_id").and_then(Value::as_str),
                a.get("created_at").and_then(Value::as_str).unwrap_or(&now),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn get_scheduled_post(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(&format!("SELECT {} FROM scheduled_posts WHERE id = ?1", Self::SCHEDULED_POST_COLS), [id], Self::scheduled_post_from_row)
            .optional()?;
        Ok(row)
    }

    pub fn list_scheduled_posts(&self, limit: usize) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(&format!("SELECT {} FROM scheduled_posts ORDER BY publish_at DESC LIMIT ?1", Self::SCHEDULED_POST_COLS))?;
        let rows = stmt.query_map([limit as i64], Self::scheduled_post_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Scheduled posts whose time has come, oldest first (RFC 3339 UTC).
    pub fn due_scheduled_posts(&self, now_utc: &str) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(&format!("SELECT {} FROM scheduled_posts WHERE status = 'scheduled' AND publish_at <= ?1 ORDER BY publish_at", Self::SCHEDULED_POST_COLS))?;
        let rows = stmt.query_map([now_utc], Self::scheduled_post_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_scheduled_post_status(&self, id: &str, status: &str, post_id: Option<&str>, post_url: Option<&str>, error: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let n = conn.execute(
            "UPDATE scheduled_posts SET status = ?2, post_id = COALESCE(?3, post_id), post_url = COALESCE(?4, post_url), error = ?5, updated_at = ?6 WHERE id = ?1",
            params![id, status, post_id, post_url, error, now()],
        )?;
        Ok(n == 1)
    }

    pub fn set_scheduled_post_stats(&self, id: &str, view_count: Option<i64>, like_count: Option<i64>) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let n = conn.execute(
            "UPDATE scheduled_posts SET view_count = COALESCE(?2, view_count), like_count = COALESCE(?3, like_count), updated_at = ?4 WHERE id = ?1",
            params![id, view_count, like_count, now()],
        )?;
        Ok(n == 1)
    }

    pub fn delete_automation(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        Ok(conn.execute("DELETE FROM automations WHERE id = ?1", [id])? == 1)
    }

    pub fn set_automation_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute("UPDATE automations SET enabled = ?2, updated_at = ?3 WHERE id = ?1", params![id, enabled as i64, now()])?;
        Ok(())
    }

    /// Record an attempt: the run it started (or none), an error/why, the
    /// next due time, and the failure counter (reset to 0 on success).
    pub fn record_automation_attempt(&self, id: &str, run_id: Option<&str>, note: Option<&str>, next_run_at: Option<&str>, failed: bool) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        if failed {
            conn.execute(
                "UPDATE automations SET last_error = ?2, failures = failures + 1, next_run_at = COALESCE(?3, next_run_at), updated_at = ?4 WHERE id = ?1",
                params![id, note, next_run_at, now()],
            )?;
        } else {
            conn.execute(
                "UPDATE automations SET last_run_id = COALESCE(?2, last_run_id), last_result = ?3, last_error = NULL, failures = 0, next_run_at = COALESCE(?4, next_run_at), updated_at = ?5 WHERE id = ?1",
                params![id, run_id, note, next_run_at, now()],
            )?;
        }
        Ok(())
    }

    /// Record a failed automation run: the run is marked `failed` with the
    /// error, the failure is counted, and after `max_failures` consecutive
    /// failures the automation is disabled in the same update, so a failure
    /// pauses it immediately instead of at the next tick. Returns true when
    /// the automation was paused by this call.
    pub fn record_automation_failure(&self, id: &str, run_id: Option<&str>, error: &str, next_run_at: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let now = now();
        let (failures, max_failures): (i64, i64) = conn
            .query_row("SELECT failures, max_failures FROM automations WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or((0, 2));
        let failures = failures + 1;
        let pause = failures >= max_failures;
        conn.execute(
            "UPDATE automations SET last_run_id = COALESCE(?7, last_run_id), last_error = ?2, failures = ?3, enabled = CASE WHEN ?4 THEN 0 ELSE enabled END, next_run_at = COALESCE(?5, next_run_at), updated_at = ?6 WHERE id = ?1",
            params![id, error, failures, pause as i64, next_run_at, now, run_id],
        )?;
        if let Some(rid) = run_id {
            conn.execute(
                "UPDATE runs SET state = 'failed', updated_at = ?2, meta = json_set(COALESCE(NULLIF(meta, ''), '{}'), '$.error', ?3) WHERE id = ?1",
                params![rid, now, error],
            )?;
        }
        Ok(pause)
    }

    /// Supersede an automation's still-pending `production.produce` approvals
    /// for a project when a new plan is queued: each old token is marked
    /// `superseded` with the run that replaced it. Returns how many were
    /// superseded.
    pub fn supersede_automation_approvals(&self, project_id: &str, new_run_id: &str) -> Result<usize> {
        let pending = self.list_approvals(Some("pending"))?;
        let conn = self.conn.lock().expect("store lock");
        let mut n = 0usize;
        for row in pending {
            if row.capability != "production.produce" {
                continue;
            }
            if row.args.get("project").and_then(Value::as_str) != Some(project_id) {
                continue;
            }
            let changed = conn.execute(
                "UPDATE approvals SET state = 'superseded', decided_at = ?2, result = ?3 WHERE token = ?1 AND state = 'pending'",
                params![row.token, now(), serde_json::json!({"superseded_by": new_run_id}).to_string()],
            )?;
            n += changed;
        }
        Ok(n)
    }

    /// Spend by one automation's own runs since `since` (RFC 3339 UTC): the
    /// ledger rows joined to runs whose mode is `automation:<id>`.
    pub fn spend_for_automation_since(&self, automation_id: &str, since: &str) -> Result<f64> {
        let conn = self.conn.lock().expect("store lock");
        let mode = format!("automation:{automation_id}");
        let total: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(s.actual_usd, s.estimated_usd)), 0) FROM spend s JOIN runs r ON r.id = s.run_id WHERE r.mode = ?1 AND s.created_at >= ?2",
            params![mode, since],
            |r| r.get(0),
        )?;
        Ok(total)
    }

    /// Runs started by automation for a project since `since` (RFC 3339).
    /// Automation runs carry mode "automation:<automation id>" so the daily
    /// limit counts only automation work, not the person's own runs.
    pub fn count_automation_runs_since(&self, automation_id: &str, since: &str) -> Result<i64> {
        let conn = self.conn.lock().expect("store lock");
        let mode = format!("automation:{automation_id}");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM runs WHERE mode = ?1 AND created_at >= ?2", params![mode, since], |r| r.get(0))?;
        Ok(n)
    }

    // ---- approvals -------------------------------------------------------

    pub fn insert_approval(&self, a: &ApprovalRow) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO approvals (token, capability, args, actor, surface, plan, state, created_at, idempotency_key)
             VALUES (?1,?2,?3,?4,?5,?6,'pending',?7,?8)",
            params![
                a.token,
                a.capability,
                a.args.to_string(),
                a.actor,
                a.surface,
                a.plan.to_string(),
                a.created_at,
                a.idempotency_key,
            ],
        )?;
        Ok(())
    }

    pub fn get_approval(&self, token: &str) -> Result<Option<ApprovalRow>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT token, capability, args, actor, surface, plan, state, created_at, decided_at, result, idempotency_key
                 FROM approvals WHERE token = ?1",
                [token],
                |r| {
                    Ok(ApprovalRow {
                        token: r.get(0)?,
                        capability: r.get(1)?,
                        args: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
                        actor: r.get(3)?,
                        surface: r.get(4)?,
                        plan: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
                        state: r.get(6)?,
                        created_at: r.get(7)?,
                        decided_at: r.get(8)?,
                        result: r.get::<_, Option<String>>(9)?.and_then(|s| serde_json::from_str(&s).ok()),
                        idempotency_key: r.get(10)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn decide_approval(&self, token: &str, state: &str, result: Option<&Value>) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let n = conn.execute(
            "UPDATE approvals SET state = ?2, decided_at = ?3, result = ?4 WHERE token = ?1 AND state = 'pending'",
            params![token, state, now(), result.map(|v| v.to_string())],
        )?;
        Ok(n == 1)
    }

    /// Atomically claim a pending token for execution: flip it to `granted`
    /// in one UPDATE guarded by `state = 'pending'`, and return the stored
    /// row only to the caller that won the claim. This must happen *before*
    /// the approved invocation runs, so two concurrent approves cannot both
    /// execute the side effect. Returns None when the token is not pending.
    pub fn claim_approval(&self, token: &str) -> Result<Option<ApprovalRow>> {
        let claimed = {
            let conn = self.conn.lock().expect("store lock");
            let n = conn.execute(
                "UPDATE approvals SET state = 'granted', decided_at = ?2 WHERE token = ?1 AND state = 'pending'",
                params![token, now()],
            )?;
            n == 1
        };
        if claimed {
            self.get_approval(token)
        } else {
            Ok(None)
        }
    }

    /// Record the outcome of an already-claimed approval (state unchanged).
    pub fn set_approval_result(&self, token: &str, result: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "UPDATE approvals SET result = ?2 WHERE token = ?1",
            params![token, result.to_string()],
        )?;
        Ok(())
    }

    pub fn list_approvals(&self, state: Option<&str>) -> Result<Vec<ApprovalRow>> {
        let conn = self.conn.lock().expect("store lock");
        // One SQL statement and one closure type, with the state as an optional
        // bound parameter, so `query_map` is monomorphized once.
        let mut stmt = conn.prepare(
            "SELECT token, capability, args, actor, surface, plan, state, created_at, decided_at, result, idempotency_key
             FROM approvals
             WHERE (?1 IS NULL OR state = ?1)
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([state], |row| {
            Ok(ApprovalRow {
                token: row.get(0)?,
                capability: row.get(1)?,
                args: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or(Value::Null),
                actor: row.get(3)?,
                surface: row.get(4)?,
                plan: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or(Value::Null),
                state: row.get(6)?,
                created_at: row.get(7)?,
                decided_at: row.get(8)?,
                result: row.get::<_, Option<String>>(9)?.and_then(|s| serde_json::from_str(&s).ok()),
                idempotency_key: row.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- personas --------------------------------------------------------

    pub fn upsert_persona(&self, id: &str, v: &Value) -> Result<()> {
        let now = now();
        let s = |k: &str| v.get(k).map(|x| x.to_string()).unwrap_or_else(|| "{}".into());
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO personas (id, name, handle, status, identity, voice, brand_kit, meta, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name, handle = excluded.handle, status = excluded.status,
               identity = excluded.identity, voice = excluded.voice, brand_kit = excluded.brand_kit,
               meta = excluded.meta, updated_at = excluded.updated_at",
            params![
                id,
                v.get("name").and_then(Value::as_str).unwrap_or("unnamed"),
                v.get("handle").and_then(Value::as_str),
                v.get("status").and_then(Value::as_str).unwrap_or("draft"),
                s("identity"),
                s("voice"),
                s("brand_kit"),
                s("meta"),
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_persona(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT id, name, handle, status, identity, voice, brand_kit, meta, created_at, updated_at FROM personas WHERE id = ?1",
                [id],
                persona_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn delete_persona(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute("DELETE FROM personas WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_personas(&self) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, handle, status, identity, voice, brand_kit, meta, created_at, updated_at FROM personas ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], persona_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- assets ----------------------------------------------------------

    /// Remove an asset from the library (the file on disk is handled by the
    /// caller). Returns true when a row was removed.
    pub fn delete_asset(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let n = conn.execute("DELETE FROM assets WHERE id = ?1", [id])?;
        Ok(n == 1)
    }

    pub fn insert_asset(&self, v: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT OR REPLACE INTO assets (id, persona_id, run_id, kind, path, url, model, prompt, job_id, meta, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                v.get("id").and_then(Value::as_str).unwrap_or(""),
                v.get("persona_id").and_then(Value::as_str),
                v.get("run_id").and_then(Value::as_str),
                v.get("kind").and_then(Value::as_str).unwrap_or("asset"),
                v.get("path").and_then(Value::as_str),
                v.get("url").and_then(Value::as_str),
                v.get("model").and_then(Value::as_str),
                v.get("prompt").and_then(Value::as_str),
                v.get("job_id").and_then(Value::as_str),
                v.get("meta").map(|x| x.to_string()).unwrap_or_else(|| "{}".into()),
                v.get("created_at").and_then(Value::as_str).unwrap_or(&now()).to_string(),
            ],
        )?;
        Ok(())
    }

    /// Assets belonging to one run (newest first). Filtering in SQL avoids
    /// loading and dropping every other run's assets on a long-lived store.
    pub fn list_assets_for_run(&self, run_id: &str, limit: usize) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT id, persona_id, run_id, kind, path, url, model, prompt, job_id, meta, created_at FROM assets WHERE run_id = ?1 ORDER BY created_at DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![run_id, limit as i64], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "persona_id": r.get::<_, Option<String>>(1)?,
                "run_id": r.get::<_, Option<String>>(2)?,
                "kind": r.get::<_, String>(3)?,
                "path": r.get::<_, Option<String>>(4)?,
                "url": r.get::<_, Option<String>>(5)?,
                "model": r.get::<_, Option<String>>(6)?,
                "prompt": r.get::<_, Option<String>>(7)?,
                "job_id": r.get::<_, Option<String>>(8)?,
                "meta": r.get::<_, String>(9)?,
                "created_at": r.get::<_, String>(10)?,
            }))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Counts of assets grouped by kind (for /api/stats) without loading rows.
    pub fn asset_counts_by_kind(&self) -> Result<std::collections::BTreeMap<String, usize>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT kind, COUNT(*) FROM assets GROUP BY kind")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))?;
        let mut out = std::collections::BTreeMap::new();
        for r in rows {
            let (k, n) = r?;
            out.insert(k, n);
        }
        Ok(out)
    }

    pub fn list_assets(&self, persona_id: Option<&str>, limit: usize) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut out = Vec::new();
        let sql = match persona_id {
            Some(_) => "SELECT id, persona_id, run_id, kind, path, url, model, prompt, job_id, meta, created_at FROM assets WHERE persona_id = ?1 ORDER BY created_at DESC LIMIT ?2",
            None => "SELECT id, persona_id, run_id, kind, path, url, model, prompt, job_id, meta, created_at FROM assets ORDER BY created_at DESC LIMIT ?1",
        };
        let mut stmt = conn.prepare(sql)?;
        let collect = |r: &rusqlite::Row<'_>| -> rusqlite::Result<Value> {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "persona_id": r.get::<_, Option<String>>(1)?,
                "run_id": r.get::<_, Option<String>>(2)?,
                "kind": r.get::<_, String>(3)?,
                "path": r.get::<_, Option<String>>(4)?,
                "url": r.get::<_, Option<String>>(5)?,
                "model": r.get::<_, Option<String>>(6)?,
                "prompt": r.get::<_, Option<String>>(7)?,
                "job_id": r.get::<_, Option<String>>(8)?,
                "meta": r.get::<_, String>(9)?,
                "created_at": r.get::<_, String>(10)?,
            }))
        };
        let rows = match persona_id {
            Some(p) => stmt.query_map(params![p, limit as i64], collect)?,
            None => stmt.query_map([limit as i64], collect)?,
        };
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- mcp servers -----------------------------------------------------

    pub fn upsert_mcp_server(&self, v: &Value) -> Result<()> {
        let now = now();
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO mcp_servers (id, name, transport, command, args, url, cwd, env_path, timeout_seconds, trust, enabled, last_error, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name, transport = excluded.transport, command = excluded.command,
               args = excluded.args, url = excluded.url, cwd = excluded.cwd, env_path = excluded.env_path,
               timeout_seconds = excluded.timeout_seconds, trust = excluded.trust, enabled = excluded.enabled,
               last_error = COALESCE(excluded.last_error, mcp_servers.last_error), updated_at = excluded.updated_at",
            params![
                v.get("id").and_then(Value::as_str).unwrap_or(""),
                v.get("name").and_then(Value::as_str).unwrap_or(""),
                v.get("transport").and_then(Value::as_str).unwrap_or("stdio"),
                v.get("command").and_then(Value::as_str),
                v.get("args").map(|x| x.to_string()).unwrap_or_else(|| "[]".into()),
                v.get("url").and_then(Value::as_str),
                v.get("cwd").and_then(Value::as_str),
                v.get("env_path").and_then(Value::as_str),
                v.get("timeout_seconds").and_then(Value::as_i64).unwrap_or(120),
                v.get("trust").and_then(Value::as_str).unwrap_or("ask"),
                v.get("enabled").and_then(Value::as_bool).unwrap_or(true) as i32,
                v.get("last_error").and_then(Value::as_str),
                v.get("created_at").and_then(Value::as_str).unwrap_or(&now),
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_mcp_servers(&self) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, transport, command, args, url, cwd, env_path, timeout_seconds, trust, enabled, last_error, created_at, updated_at FROM mcp_servers ORDER BY name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "transport": r.get::<_, String>(2)?,
                "command": r.get::<_, Option<String>>(3)?,
                "args": r.get::<_, String>(4)?,
                "url": r.get::<_, Option<String>>(5)?,
                "cwd": r.get::<_, Option<String>>(6)?,
                "env_path": r.get::<_, Option<String>>(7)?,
                "timeout_seconds": r.get::<_, i64>(8)?,
                "trust": r.get::<_, String>(9)?,
                "enabled": r.get::<_, i64>(10)? != 0,
                "last_error": r.get::<_, Option<String>>(11)?,
                "created_at": r.get::<_, String>(12)?,
                "updated_at": r.get::<_, String>(13)?,
            }))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_mcp_server(&self, id: &str) -> Result<Option<Value>> {
        Ok(self
            .list_mcp_servers()?
            .into_iter()
            .find(|v| v.get("id").and_then(Value::as_str) == Some(id)))
    }

    pub fn delete_mcp_server(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("store lock");
        let n = conn.execute("DELETE FROM mcp_servers WHERE id = ?1", [id])?;
        Ok(n == 1)
    }

    // ---- idempotency -----------------------------------------------------

    pub fn idempotent_lookup(&self, key: &str, capability: &str) -> Result<Option<(String, Value)>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row(
                "SELECT args_hash, result FROM idempotency WHERE key = ?1 AND capability = ?2",
                params![key, capability],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(row.map(|(h, j)| (h, serde_json::from_str(&j).unwrap_or(Value::Null))))
    }

    pub fn idempotent_store(&self, key: &str, capability: &str, args_hash: &str, result: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT OR REPLACE INTO idempotency (key, capability, args_hash, result, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![key, capability, args_hash, result.to_string(), now()],
        )?;
        Ok(())
    }

    // ---- projects / episodes / scenes / shots ----------------------------

    /// Create or update a project from a JSON document.
    pub fn upsert_project(&self, id: &str, v: &Value) -> Result<()> {
        let now = now();
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO projects (id, title, kind, brief, state, meta, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?7)
             ON CONFLICT(id) DO UPDATE SET
               title = excluded.title, kind = excluded.kind, brief = excluded.brief,
               state = excluded.state, meta = excluded.meta, updated_at = excluded.updated_at",
            params![
                id,
                v.get("title").and_then(Value::as_str).unwrap_or("untitled"),
                v.get("kind").and_then(Value::as_str).unwrap_or("ugc"),
                v.get("brief").and_then(Value::as_str).unwrap_or(""),
                v.get("state").and_then(Value::as_str).unwrap_or("draft"),
                v.get("meta").map(|m| m.to_string()).unwrap_or_else(|| "{}".into()),
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_project(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let row = conn
            .query_row("SELECT id, title, kind, brief, state, meta, created_at, updated_at FROM projects WHERE id = ?1", [id], project_from_row)
            .optional()?;
        Ok(row)
    }

    pub fn list_projects(&self, limit: usize) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT id, title, kind, brief, state, meta, created_at, updated_at FROM projects ORDER BY updated_at DESC LIMIT ?1")?;
        let rows = stmt.query_map([limit as i64], project_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_project_state(&self, id: &str, state: &str) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute("UPDATE projects SET state = ?2, updated_at = ?3 WHERE id = ?1", params![id, state, now()])?;
        Ok(())
    }

    pub fn delete_project(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn upsert_episode(&self, ep: &Value) -> Result<()> {
        let now = now();
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO episodes (id, project_id, seq, title, brief, state, run_id, meta, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)
             ON CONFLICT(id) DO UPDATE SET
               seq = excluded.seq, title = excluded.title, brief = excluded.brief,
               state = excluded.state, run_id = excluded.run_id, meta = excluded.meta, updated_at = excluded.updated_at",
            params![
                ep.get("id").and_then(Value::as_str).unwrap_or(""),
                ep.get("project_id").and_then(Value::as_str).unwrap_or(""),
                ep.get("seq").and_then(Value::as_i64).unwrap_or(1),
                ep.get("title").and_then(Value::as_str).unwrap_or("Episode"),
                ep.get("brief").and_then(Value::as_str).unwrap_or(""),
                ep.get("state").and_then(Value::as_str).unwrap_or("draft"),
                ep.get("run_id").and_then(Value::as_str),
                ep.get("meta").map(|m| m.to_string()).unwrap_or_else(|| "{}".into()),
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_episodes(&self, project_id: &str) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT id, project_id, seq, title, brief, state, run_id, meta, created_at FROM episodes WHERE project_id = ?1 ORDER BY seq")?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?, "seq": r.get::<_, i64>(2)?,
                "title": r.get::<_, String>(3)?, "brief": r.get::<_, String>(4)?, "state": r.get::<_, String>(5)?,
                "run_id": r.get::<_, Option<String>>(6)?, "meta": serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
                "created_at": r.get::<_, String>(8)?,
            }))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_episode(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        Ok(conn
            .query_row(
                "SELECT id, project_id, seq, title, brief, state, run_id, meta, created_at FROM episodes WHERE id = ?1",
                [id],
                |r| {
                    Ok(serde_json::json!({
                        "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?, "seq": r.get::<_, i64>(2)?,
                        "title": r.get::<_, String>(3)?, "brief": r.get::<_, String>(4)?, "state": r.get::<_, String>(5)?,
                        "run_id": r.get::<_, Option<String>>(6)?, "meta": serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
                        "created_at": r.get::<_, String>(8)?,
                    }))
                },
            )
            .optional()?)
    }

    pub fn upsert_scene(&self, s: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO scenes (id, episode_id, seq, title, setting, action, dialogue, persona_id, state, meta, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               seq = excluded.seq, title = excluded.title, setting = excluded.setting, action = excluded.action,
               dialogue = excluded.dialogue, persona_id = excluded.persona_id, state = excluded.state, meta = excluded.meta",
            params![
                s.get("id").and_then(Value::as_str).unwrap_or(""),
                s.get("episode_id").and_then(Value::as_str).unwrap_or(""),
                s.get("seq").and_then(Value::as_i64).unwrap_or(1),
                s.get("title").and_then(Value::as_str).unwrap_or(""),
                s.get("setting").and_then(Value::as_str).unwrap_or(""),
                s.get("action").and_then(Value::as_str).unwrap_or(""),
                s.get("dialogue").and_then(Value::as_str).unwrap_or(""),
                s.get("persona_id").and_then(Value::as_str),
                s.get("state").and_then(Value::as_str).unwrap_or("draft"),
                s.get("meta").map(|m| m.to_string()).unwrap_or_else(|| "{}".into()),
                now()
            ],
        )?;
        Ok(())
    }

    pub fn list_scenes(&self, episode_id: &str) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT id, episode_id, seq, title, setting, action, dialogue, persona_id, state, meta, created_at FROM scenes WHERE episode_id = ?1 ORDER BY seq")?;
        let rows = stmt.query_map([episode_id], scene_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_scene(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        Ok(conn
            .query_row("SELECT id, episode_id, seq, title, setting, action, dialogue, persona_id, state, meta, created_at FROM scenes WHERE id = ?1", [id], scene_from_row)
            .optional()?)
    }

    pub fn upsert_shot(&self, s: &Value) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT INTO shots (id, scene_id, seq, prompt, duration, state, job_id, asset_path, meta, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
               seq = excluded.seq, prompt = excluded.prompt, duration = excluded.duration, state = excluded.state,
               job_id = excluded.job_id, asset_path = excluded.asset_path, meta = excluded.meta",
            params![
                s.get("id").and_then(Value::as_str).unwrap_or(""),
                s.get("scene_id").and_then(Value::as_str).unwrap_or(""),
                s.get("seq").and_then(Value::as_i64).unwrap_or(1),
                s.get("prompt").and_then(Value::as_str).unwrap_or(""),
                s.get("duration").and_then(Value::as_i64).unwrap_or(5),
                s.get("state").and_then(Value::as_str).unwrap_or("draft"),
                s.get("job_id").and_then(Value::as_str),
                s.get("asset_path").and_then(Value::as_str),
                s.get("meta").map(|m| m.to_string()).unwrap_or_else(|| "{}".into()),
                now()
            ],
        )?;
        Ok(())
    }

    pub fn list_shots(&self, scene_id: &str) -> Result<Vec<Value>> {
        let conn = self.conn.lock().expect("store lock");
        let mut stmt = conn.prepare("SELECT id, scene_id, seq, prompt, duration, state, job_id, asset_path, meta, created_at FROM shots WHERE scene_id = ?1 ORDER BY seq")?;
        let rows = stmt.query_map([scene_id], shot_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_shot(&self, id: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().expect("store lock");
        Ok(conn
            .query_row("SELECT id, scene_id, seq, prompt, duration, state, job_id, asset_path, meta, created_at FROM shots WHERE id = ?1", [id], shot_from_row)
            .optional()?)
    }

    // ---- settings --------------------------------------------------------

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().expect("store lock");
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("store lock");
        let v = conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        Ok(v)
    }
}

fn spend_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SpendRow> {
    Ok(SpendRow {
        id: r.get(0)?,
        run_id: r.get(1)?,
        capability: r.get(2)?,
        model: r.get(3)?,
        provider: r.get(4)?,
        kind: r.get(5)?,
        estimated_usd: r.get(6)?,
        actual_usd: r.get(7)?,
        job_id: r.get(8)?,
        status: r.get(9)?,
        output: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn project_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(serde_json::json!({
        "id": r.get::<_, String>(0)?,
        "title": r.get::<_, String>(1)?,
        "kind": r.get::<_, String>(2)?,
        "brief": r.get::<_, String>(3)?,
        "state": r.get::<_, String>(4)?,
        "meta": serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
        "created_at": r.get::<_, String>(6)?,
        "updated_at": r.get::<_, String>(7)?,
    }))
}

fn scene_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(serde_json::json!({
        "id": r.get::<_, String>(0)?,
        "episode_id": r.get::<_, String>(1)?,
        "seq": r.get::<_, i64>(2)?,
        "title": r.get::<_, String>(3)?,
        "setting": r.get::<_, String>(4)?,
        "action": r.get::<_, String>(5)?,
        "dialogue": r.get::<_, String>(6)?,
        "persona_id": r.get::<_, Option<String>>(7)?,
        "state": r.get::<_, String>(8)?,
        "meta": serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or(Value::Null),
        "created_at": r.get::<_, String>(10)?,
    }))
}

fn shot_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(serde_json::json!({
        "id": r.get::<_, String>(0)?,
        "scene_id": r.get::<_, String>(1)?,
        "seq": r.get::<_, i64>(2)?,
        "prompt": r.get::<_, String>(3)?,
        "duration": r.get::<_, i64>(4)?,
        "state": r.get::<_, String>(5)?,
        "job_id": r.get::<_, Option<String>>(6)?,
        "asset_path": r.get::<_, Option<String>>(7)?,
        "meta": serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or(Value::Null),
        "created_at": r.get::<_, String>(9)?,
    }))
}

fn persona_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(serde_json::json!({
        "id": r.get::<_, String>(0)?,
        "name": r.get::<_, String>(1)?,
        "handle": r.get::<_, Option<String>>(2)?,
        "status": r.get::<_, String>(3)?,
        "identity": serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null),
        "voice": serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
        "brand_kit": serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
        "meta": serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
        "created_at": r.get::<_, String>(8)?,
        "updated_at": r.get::<_, String>(9)?,
    }))
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_opens_and_round_trips_runs_and_audit() {
        let store = Store::open_in_memory().unwrap();
        store.create_run("run-1", "make a reel", "cli").unwrap();
        store.add_run_cost("run-1", 0.42).unwrap();
        let run = store.get_run("run-1").unwrap().unwrap();
        assert_eq!(run.goal, "make a reel");
        assert!((run.cost_usd - 0.42).abs() < 1e-9);

        store
            .insert_audit(&AuditRecord {
                at: now(),
                actor: "human:cli".into(),
                surface: "cli".into(),
                capability: "media.generate_image".into(),
                tier: "remote".into(),
                effect: "remote".into(),
                dry_run: false,
                outcome: "ok".into(),
                error_code: None,
                duration_ms: 12,
                args: serde_json::json!({"model": "x"}),
                result: serde_json::json!({"ok": true}),
                run_id: Some("run-1".into()),
            })
            .unwrap();
        assert_eq!(store.recent_audit(10).unwrap().len(), 1);
    }

    #[test]
    fn approvals_are_single_use() {
        let store = Store::open_in_memory().unwrap();
        let a = ApprovalRow {
            token: "tok".into(),
            capability: "media.generate_video".into(),
            args: serde_json::json!({}),
            actor: "agent:x".into(),
            surface: "mcp".into(),
            plan: serde_json::json!({}),
            state: "pending".into(),
            created_at: now(),
            decided_at: None,
            result: None,
            idempotency_key: None,
        };
        store.insert_approval(&a).unwrap();
        assert!(store.decide_approval("tok", "granted", None).unwrap());
        assert!(!store.decide_approval("tok", "denied", None).unwrap());
        assert_eq!(store.get_approval("tok").unwrap().unwrap().state, "granted");
    }

    #[test]
    fn spend_total_counts_actual_over_estimate() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert_spend(&SpendRow {
                id: "s1".into(),
                run_id: None,
                capability: "media.generate_video".into(),
                model: "m".into(),
                provider: "openrouter".into(),
                kind: "video".into(),
                estimated_usd: 0.5,
                actual_usd: Some(0.4),
                job_id: None,
                status: "completed".into(),
                output: None,
                created_at: now(),
            })
            .unwrap();
        assert!((store.spend_total(None).unwrap() - 0.4).abs() < 1e-9);
    }

    #[test]
    fn mcp_servers_round_trip_and_update() {
        // Regression: the upsert once bound 14 values to 13 placeholders.
        let store = Store::open_in_memory().unwrap();
        let mut row = serde_json::json!({
            "id": "srv", "name": "Server", "transport": "stdio", "command": "npx",
            "args": ["-y", "tool"], "trust": "ask", "enabled": true, "timeout_seconds": 30
        });
        store.upsert_mcp_server(&row).unwrap();
        let got = store.get_mcp_server("srv").unwrap().unwrap();
        assert_eq!(got["name"], "Server");
        assert_eq!(got["trust"], "ask");
        assert_eq!(got["enabled"], true);

        // An update through the same upsert path (trust change) must also work.
        row["trust"] = serde_json::json!("deny");
        row["enabled"] = serde_json::json!(false);
        store.upsert_mcp_server(&row).unwrap();
        let got = store.get_mcp_server("srv").unwrap().unwrap();
        assert_eq!(got["trust"], "deny");
        assert_eq!(got["enabled"], false);
        assert_eq!(store.list_mcp_servers().unwrap().len(), 1);

        assert!(store.delete_mcp_server("srv").unwrap());
        assert!(store.get_mcp_server("srv").unwrap().is_none());
    }

    #[test]
    fn personas_round_trip() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_persona(
                "p1",
                &serde_json::json!({
                    "name": "Maya", "handle": "@maya", "status": "active",
                    "identity": {"reference_images": []},
                    "voice": {"model": "elevenlabs/eleven-v3", "voice": "sarah"},
                    "brand_kit": {"palette": ["#fff"]}
                }),
            )
            .unwrap();
        let p = store.get_persona("p1").unwrap().unwrap();
        assert_eq!(p["name"], "Maya");
        assert_eq!(p["voice"]["voice"], "sarah");
        assert_eq!(store.list_personas().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod automation_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn automations_round_trip_and_due_filter_works() {
        let st = Store::open_in_memory().unwrap();
        st.upsert_automation(&json!({"id": "a1", "project_id": "p1", "name": "Daily", "spec": "daily 09:00", "mode": "go", "enabled": true, "max_runs_per_day": 5, "next_run_at": "2026-01-01T08:00:00Z", "created_at": now()})).unwrap();
        st.upsert_automation(&json!({"id": "a2", "project_id": "p1", "name": "Off", "spec": "daily 09:00", "enabled": false, "next_run_at": "2026-01-01T08:00:00Z", "created_at": now()})).unwrap();
        st.upsert_automation(&json!({"id": "a3", "project_id": "p2", "name": "Later", "spec": "daily 09:00", "enabled": true, "next_run_at": "2026-02-01T08:00:00Z", "created_at": now()})).unwrap();
        assert_eq!(st.list_automations(Some("p1")).unwrap().len(), 2);
        let due = st.due_automations("2026-01-01T09:00:00Z").unwrap();
        assert_eq!(due.len(), 1, "only the enabled one at or before now: {due:?}");
        assert_eq!(due[0]["id"], "a1");
        assert_eq!(due[0]["max_runs_per_day"], 5);
        assert_eq!(due[0]["mode"], "go");
        // An attempt updates counters: success resets failures, failure increments.
        st.record_automation_attempt("a1", Some("run_1"), Some("started"), Some("2026-01-02T08:00:00Z"), false).unwrap();
        let a = st.get_automation("a1").unwrap().unwrap();
        assert_eq!(a["last_run_id"], "run_1"); assert_eq!(a["failures"], 0); assert_eq!(a["next_run_at"], "2026-01-02T08:00:00Z");
        st.record_automation_attempt("a1", None, Some("budget spent"), None, true).unwrap();
        st.record_automation_attempt("a1", None, Some("budget spent"), None, true).unwrap();
        let a = st.get_automation("a1").unwrap().unwrap();
        assert_eq!(a["failures"], 2); assert_eq!(a["last_error"], "budget spent");
        st.record_automation_attempt("a1", Some("run_2"), Some("started"), None, false).unwrap();
        assert_eq!(st.get_automation("a1").unwrap().unwrap()["failures"], 0);
        // Daily count only counts runs whose mode is automation:<id>.
        st.create_run("r_auto", "auto", "automation:a1").unwrap();
        st.create_run("r_manual", "manual", "studio").unwrap();
        assert_eq!(st.count_automation_runs_since("a1", "2000-01-01T00:00:00Z").unwrap(), 1);
        st.set_automation_enabled("a1", false).unwrap();
        assert_eq!(st.due_automations("2026-03-01T00:00:00Z").unwrap().len(), 1, "a1 disabled, a3 due");
        assert!(st.delete_automation("a1").unwrap());
        assert!(st.get_automation("a1").unwrap().is_none());
    }
}
