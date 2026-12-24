//! Provider and model management: which AI providers troupe talks to, which
//! model does which job, and whether they answer — the troupe equivalent of
//! devd's Models settings.
//!
//! - `provider.status` (read): every provider, whether it is configured
//!   (key presence only, never the key), the model assigned to each role,
//!   and the packs routing (talking anchor / still / TTS).
//! - `provider.configure` (write, human-only): change a role's model (or the
//!   speech voice, BeatAPI base URL, budget cap) and persist it to
//!   `settings.toml`. Agents can read the configuration; only a person can
//!   change where money goes.
//! - `provider.test` (exec): ping the providers' model catalogues and
//!   report counts/errors per endpoint. Costs nothing.
//!
//! Assignments live in `Settings` and are honoured by the pipelines:
//! text/image/video/speech models and the speech voice are the settings
//! defaults every media capability falls back to, so changing them here
//! changes what production runs use.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Settings, Tier, TroupeError};

use crate::models;
use crate::openrouter::Client;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ConfigureArgs {
    /// Which assignment to change: `text`, `image`, `video`, `speech`, `voice`, `beatapi_base_url` or `budget_cap_usd`.
    pub role: String,
    /// The model slug to assign (for text/image/video/speech), the provider
    /// voice id (for voice), the BeatAPI base URL (https), or ignored for budget_cap_usd.
    pub model: Option<String>,
    /// For `budget_cap_usd`: the new cap in USD (>= 0; 0 disables the cap).
    pub budget_usd: Option<f64>,
    /// For `openrouter_api_key`: the OpenRouter key to store in settings.toml
    /// (owner-only file). Never echoed back in the outcome or the audit trail.
    pub api_key: Option<String>,
    /// For `beatapi_api_key`: the BeatAPI key, written to an owner-only file
    /// under the troupe home (the data dir), never the database.
    pub clear: Option<bool>,
}

fn key_source(ctx: &Ctx) -> &'static str {
    if std::env::var("OPENROUTER_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        "environment"
    } else if ctx.settings.api_key().map(|k| !k.trim().is_empty()).unwrap_or(false) {
        "settings"
    } else {
        "none"
    }
}

fn assignments(ctx: &Ctx) -> Value {
    json!({
        "text": ctx.settings.text_model,
        "image": ctx.settings.image_model,
        "video": ctx.settings.video_model,
        "speech": ctx.settings.speech_model,
        "voice": ctx.settings.speech_voice,
        "beatapi_base_url": ctx.settings.beatapi_base_url.clone().unwrap_or_default(),
        "budget_cap_usd": ctx.settings.budget_cap_usd,
    })
}

/// The packs router's provider choices (talking anchor / still push-in / TTS),
/// read from the seeded providers.json when present.
fn packs_routing(ctx: &Ctx) -> Value {
    // troupe-packs owns providers.json; read the same file it reads.
    let path = ctx.paths.root.join("config").join("providers.json");
    let cfg: Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let pick = |key: &str| {
        json!({
            "provider": cfg.pointer(&format!("/{key}/provider")).cloned().unwrap_or(Value::Null),
            "model": cfg.pointer(&format!("/{key}/model")).cloned().unwrap_or(Value::Null),
        })
    };
    json!({
        "talking_anchor": pick("talking_anchor"),
        "still_push_in": pick("still_push_in"),
        "tts": pick("tts"),
        "source": if cfg.is_null() { "defaults (no providers.json under the troupe home yet)" } else { "config/providers.json" },
    })
}

fn status_data(ctx: &Ctx) -> Value {
    let source = key_source(ctx);
    json!({
        "providers": [
            {
                "id": "beatapi",
                "configured": beatapi_configured(ctx),
                "key_source": beatapi_source(ctx),
                "key_hint": beatapi_key(ctx).map(|(_, k)| mask_key(Some(&k))).unwrap_or_default(),
                "base_url": ctx.settings.beatapi_base_url.clone().unwrap_or_else(|| "https://api.beatapi.io".into()),
                "roles": ["talking_anchor"],
                "note": "Only used by the mini-studio packs when talking_anchor.provider is beatapi.",
            },
            {
                "id": "openrouter",
                "configured": source != "none",
                "key_source": source,
                "key_hint": mask_key(ctx.settings.api_key()),
                "origin": ctx.settings.openrouter_origin,
                "roles": ["text", "image", "video", "speech"],
                "note": "One key drives media.text/image/video/speech and the creative tools.",
            },
        ],
        "assignments": assignments(ctx),
        "packs_routing": packs_routing(ctx),
        "budget_cap_usd": ctx.settings.budget_cap_usd,
        "approval_threshold_usd": ctx.settings.approval_threshold_usd,
        "settings_file": ctx.paths.settings_file().display().to_string(),
    })
}

fn beatapi_configured(ctx: &Ctx) -> bool {
    beatapi_source(ctx) != "none"
}
/// The first of these places holding a non-empty `BEATAPI_API_KEY=` line, in
/// the same order the packs' BeatAPI client reads it: the environment, then
/// `beatapi.env` in the troupe home or the working directory, then the
/// directory the executable sits in. Returns (source label, key).
pub fn beatapi_key(ctx: &Ctx) -> Option<(&'static str, String)> {
    if let Ok(v) = std::env::var("BEATAPI_API_KEY") {
        if !v.trim().is_empty() {
            return Some(("environment", v));
        }
    }
    let read = |p: std::path::PathBuf| -> Option<String> {
        let text = std::fs::read_to_string(p).ok()?;
        text.lines()
            .find_map(|l| l.trim().strip_prefix("BEATAPI_API_KEY=").map(|k| k.trim().trim_matches('"').to_string()))
            .filter(|k| !k.is_empty())
    };
    let mut candidates = vec![ctx.paths.root.join("beatapi.env")];
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("beatapi.env"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("beatapi.env"));
        }
    }
    candidates.into_iter().find_map(|p| read(p).map(|k| ("settings", k)))
}

pub fn beatapi_source(ctx: &Ctx) -> &'static str {
    beatapi_key(ctx).map(|(src, _)| src).unwrap_or("none")
}

/// A masked hint of a stored key ("sk-or-…4f2a"), never the key itself.
fn mask_key(key: Option<&str>) -> String {
    match key.map(str::trim) {
        Some(k) if !k.is_empty() => {
            if k.len() <= 8 {
                "••••".to_string()
            } else {
                format!("{}…{}", &k[..k.len().min(7)], &k[k.len() - 4..])
            }
        }
        _ => String::new(),
    }
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<troupe_core::capability::Empty>("provider.status", "Show providers and model assignments")
        .description("Reports each AI provider (configured or not, key source only — never the key), the model assigned to every role (text/image/video/speech/voice), the BeatAPI base URL, the budget cap, and how the mini-studio packs route anchors/stills/TTS.")
        .group("provider")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Report providers and model assignments")),
            |ctx, _| Ok(Outcome::with_data("provider status", status_data(ctx))),
        )?;

    registry
        .define::<ConfigureArgs>("provider.configure", "Assign a model to a role (human only)")
        .description("Changes one model assignment (text/image/video/speech model, speech voice, BeatAPI base URL, or budget cap) and persists it to settings.toml. Human-only: an agent can read provider.status but cannot redirect spend to a different model. Takes effect for new invocations (restart a long-running troupe web/server process to re-read settings).")
        .group("provider")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(plan_configure, apply_configure)?;

    registry
        .define::<troupe_core::capability::Empty>("provider.test", "Ping the providers' model catalogues")
        .description("Calls the OpenRouter video/image/speech model-list endpoints and reports counts (and per-endpoint errors) without spending. BeatAPI has no unauthenticated ping, so it reports configuration only.")
        .group("provider")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Ping provider model catalogues")),
            |ctx, _| {
                let client = Client::new(ctx);
                let mut results = json!({});
                let mut failures = 0;
                for (name, res) in [
                    ("openrouter_video_models", client.video_models().map(|v| v.len())),
                    ("openrouter_image_models", client.image_models().map(|v| v.len())),
                    ("openrouter_speech_models", client.speech_models().map(|v| v.len())),
                ] {
                    match res {
                        Ok(n) => results[name] = json!({"ok": true, "count": n}),
                        Err(e) => {
                            failures += 1;
                            results[name] = json!({"ok": false, "error": e.to_string()});
                        }
                    }
                }
                results["beatapi"] = json!({
                    "ok": true,
                    "configured": std::env::var("BEATAPI_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false),
                    "note": "no unauthenticated ping endpoint; configuration only",
                });
                results["openrouter_key_configured"] = json!(key_source(ctx) != "none");
                Ok(Outcome::with_data(
                    format!("provider test: {failures} endpoint(s) failed"),
                    json!({"results": results, "failures": failures, "assignments": assignments(ctx)}),
                ))
            },
        )?;

    Ok(())
}

fn plan_configure(_: &Ctx, a: &ConfigureArgs) -> Result<Plan> {
    validate_configure(a)?;
    Ok(Plan::new(format!("Assign {} = {}", a.role, a.model.clone().unwrap_or_else(|| a.budget_usd.map(|b| b.to_string()).unwrap_or_default())))
        .step(format!("Persist the new {} assignment to settings.toml", a.role))
        .step("Subsequent invocations use the new assignment"))
}

fn validate_configure(a: &ConfigureArgs) -> Result<()> {
    match a.role.as_str() {
        "text" | "image" | "video" | "speech" => {
            let m = a.model.as_deref().unwrap_or("").trim();
            if m.is_empty() || m.len() > 200 || m.chars().any(|c| c.is_control()) {
                return Err(TroupeError::invalid(format!("`model` for role `{}` must be a non-empty model slug", a.role)));
            }
            Ok(())
        }
        "voice" => {
            let v = a.model.as_deref().unwrap_or("").trim();
            if !models::is_provider_voice(v) {
                return Err(TroupeError::invalid(format!(
                    "voice `{v}` does not look like a provider voice id (e.g. af_bella, alloy, sarah); refusing to assign a label the TTS provider will reject"
                )));
            }
            Ok(())
        }
        "beatapi_base_url" => {
            let v = a.model.as_deref().unwrap_or("").trim();
            if !v.starts_with("https://") {
                return Err(TroupeError::invalid("beatapi_base_url must be an https URL"));
            }
            Ok(())
        }
        "budget_cap_usd" => match a.budget_usd {
            Some(b) if b.is_finite() && b >= 0.0 => Ok(()),
            _ => Err(TroupeError::invalid("`budget_usd` must be a finite number >= 0 for role `budget_cap_usd`")),
        },
        "openrouter_api_key" | "beatapi_api_key" => {
            if a.clear.unwrap_or(false) {
                return Ok(());
            }
            match a.api_key.as_deref().map(str::trim) {
                Some(k) if !k.is_empty() && k.len() <= 512 && !k.chars().any(|c| c.is_control() || c.is_whitespace()) => Ok(()),
                _ => Err(TroupeError::invalid("`api_key` must be a non-empty key without spaces (or pass clear=true to remove the stored key)")),
            }
        }
        other => Err(TroupeError::invalid(format!("unknown role `{other}` (text|image|video|speech|voice|beatapi_base_url|budget_cap_usd|openrouter_api_key|beatapi_api_key)"))),
    }
}

fn apply_configure(ctx: &Ctx, a: &ConfigureArgs) -> Result<Outcome> {
    validate_configure(a)?;
    let mut settings: Settings = (*ctx.settings).clone();
    let model = a.model.clone().unwrap_or_default();
    if a.role == "beatapi_api_key" {
        let file = ctx.paths.root.join("beatapi.env");
        if a.clear.unwrap_or(false) {
            let _ = std::fs::remove_file(&file);
        } else {
            let key = a.api_key.clone().unwrap_or_default();
            std::fs::write(&file, format!("BEATAPI_API_KEY={}\n", key.trim())).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", file.display())))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
            }
        }
        return Ok(Outcome::with_data(
            if a.clear.unwrap_or(false) { "BeatAPI key removed".to_string() } else { format!("BeatAPI key saved to {}", file.display()) },
            json!({"role": "beatapi_api_key", "configured": !a.clear.unwrap_or(false), "file": file.display().to_string(), "assignments": assignments(ctx)}),
        ));
    }
    match a.role.as_str() {
        "text" => settings.text_model = model.trim().to_string(),
        "image" => settings.image_model = model.trim().to_string(),
        "video" => settings.video_model = model.trim().to_string(),
        "speech" => settings.speech_model = model.trim().to_string(),
        "voice" => settings.speech_voice = model.trim().to_string(),
        "beatapi_base_url" => settings.beatapi_base_url = Some(model.trim().trim_end_matches('/').to_string()),
        "budget_cap_usd" => settings.budget_cap_usd = a.budget_usd.unwrap_or(0.0),
        "openrouter_api_key" => settings.openrouter_api_key = if a.clear.unwrap_or(false) { None } else { a.api_key.clone() },
        _ => unreachable!("validated above"),
    }
    let file = ctx.paths.settings_file();
    settings
        .save(&file)
        .map_err(|e| TroupeError::internal(format!("cannot save settings to {}: {e}", file.display())))?;
    #[cfg(unix)]
    {
        // settings.toml can hold the API key: keep it owner-only.
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
    Ok(Outcome::with_data(
        format!("{} assigned and saved to {}", a.role, file.display()),
        json!({
            "role": a.role,
            "assignments": {
                "text": settings.text_model,
                "image": settings.image_model,
                "video": settings.video_model,
                "speech": settings.speech_model,
                "voice": settings.speech_voice,
                "beatapi_base_url": settings.beatapi_base_url.clone().unwrap_or_default(),
                "budget_cap_usd": settings.budget_cap_usd,
            },
            "note": "Persisted to settings.toml; new CLI invocations use it immediately, a long-running web/server process re-reads settings on restart.",
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn beatapi_key_is_read_from_beatapi_env_in_the_troupe_home() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::new(
            Arc::new(troupe_core::Store::open_in_memory().unwrap()),
            Arc::new(troupe_core::Paths::rooted(dir.path())),
            Arc::new(troupe_core::Settings::default()),
            troupe_core::Actor::human(troupe_core::Surface::Cli),
            troupe_core::Surface::Cli,
        );
        // No env var in tests; a key in beatapi.env counts as configured.
        if std::env::var_os("BEATAPI_API_KEY").is_none() {
            assert_eq!(beatapi_source(&ctx), "none");
            std::fs::write(dir.path().join("beatapi.env"), "BEATAPI_API_KEY=ba-test-0123456789abcdef\n").unwrap();
            assert_eq!(beatapi_source(&ctx), "settings");
            assert!(beatapi_configured(&ctx));
            let (_, key) = beatapi_key(&ctx).unwrap();
            assert_eq!(mask_key(Some(&key)), "ba-test…cdef");
            // An empty value is not a key.
            std::fs::write(dir.path().join("beatapi.env"), "BEATAPI_API_KEY=\n").unwrap();
            assert_eq!(beatapi_source(&ctx), "none");
        }
    }
}
