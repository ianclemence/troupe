//! QA: the rules a clip must pass before it is considered finished.
//!
//! - Duration is inside the character's `generation_defaults.duration_range`.
//! - The spoken hook matches the on-screen hook within the first 3 seconds.
//! - Exactly one promo feature, and its beat(s) fall inside `promo_window`
//!   (normally the final 7-10 seconds).
//! - No unbanned claim or disclaimer wording unless the pack allows it.
//! - The generation log names `hero_scene`, `face_lock` and the `look_id` for
//!   every generated visual.
//! - Collage guard: every image handed to a model came from the pack's own
//!   `refs/` (or assets/) whitelist, not an arbitrary path.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::models::{Character, Script};
use crate::pack;

/// Claims / disclaimers that are not allowed unless `generation_defaults.allow_claims` is true.
pub const BANNED_PHRASES: &[&str] = &["doctor recommended", "clinically proven", "guaranteed results", "cure", "100% safe", "#ad", "paid partnership"];

fn words(s: &str) -> BTreeSet<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Jaccard-style overlap of the meaningful words in two lines (stop words ignored).
pub fn hook_overlap(spoken: &str, on_screen: &str) -> f64 {
    const STOP: &[&str] = &["a", "an", "the", "and", "i", "you", "to", "of", "it", "is", "in", "on", "for", "my", "me", "that", "this", "its", "s"];
    let a: BTreeSet<String> = words(spoken).into_iter().filter(|w| w.len() > 1 && !STOP.contains(&w.as_str())).collect();
    let b: BTreeSet<String> = words(on_screen).into_iter().filter(|w| w.len() > 1 && !STOP.contains(&w.as_str())).collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.intersection(&b).count() as f64;
    let smaller = a.len().min(b.len()) as f64;
    common / smaller
}

/// A generation log entry: what was actually handed to a model/provider.
#[derive(Debug, Clone)]
pub struct GenLog {
    pub beat: usize,
    pub kind: String,
    pub provider: String,
    pub model: String,
    pub references: Vec<String>,
    pub look_id: Option<String>,
    pub generated: bool,
    pub usd: f64,
    pub seconds: f64,
}

fn check(name: &str, ok: bool, detail: String) -> Value {
    json!({"name": name, "ok": ok, "detail": detail})
}

/// Run every QA check. `log` is the generation log produced by the renderer.
pub fn run_qa(ctx: &troupe_core::Ctx, character: &Character, script: &Script, log: &[GenLog], assembled_duration: Option<f64>) -> Value {
    let mut checks: Vec<Value> = Vec::new();
    let dur = assembled_duration.unwrap_or_else(|| script.beats.last().map(|b| b.t_end).unwrap_or(0.0));

    // 1. Duration range.
    {
        let range = character.generation_defaults.get("duration_range").and_then(Value::as_array);
        match range {
            Some(a) if a.len() == 2 => {
                let lo = a[0].as_f64().unwrap_or(0.0);
                let hi = a[1].as_f64().unwrap_or(f64::MAX);
                let ok = dur >= lo - 0.05 && dur <= hi + 0.05;
                checks.push(check("duration_range", ok, format!("assembled {dur:.2}s; pack allows {lo:.0}-{hi:.0}s")));
            }
            _ => checks.push(check("duration_range", true, "pack sets no duration_range".into())),
        }
    }
    // 1b. Target duration, when set.
    if let Some(target) = script.target_duration {
        let ok = (dur - target).abs() <= 1.5;
        checks.push(check("target_duration", ok, format!("assembled {dur:.2}s; script targets {target:.0}s")));
    }

    // 2. Hook: the on-screen hook is visible from the start (text appears at
    //    0s, so the first 1.5s are covered) and the spoken hook in the opening
    //    beat says the same thing. The opening beat is usually 3-6s long.
    {
        let first = script.beats.first();
        let starts_at_zero = first.map(|b| b.t_start <= 0.001).unwrap_or(false);
        let hook_visible = first.map(|b| b.t_end >= 1.5).unwrap_or(false);
        let has_on_screen = first.and_then(|b| b.on_screen.as_deref()).map(|s| !s.trim().is_empty()).unwrap_or(false);
        let vo = first.and_then(|b| b.vo.clone()).unwrap_or_default();
        let os = first.and_then(|b| b.on_screen.clone()).unwrap_or_default();
        let overlap = hook_overlap(&vo, &os);
        let ok = starts_at_zero && hook_visible && has_on_screen && overlap >= 0.5;
        checks.push(check(
            "hook_first_3s",
            ok,
            format!(
                "opening beat {:.1}-{:.1}s; on-screen hook present: {has_on_screen}; on_screen/vo word overlap {:.0}%",
                first.map(|b| b.t_start).unwrap_or(0.0),
                first.map(|b| b.t_end).unwrap_or(0.0),
                overlap * 100.0
            ),
        ));
    }

    // 3. Promo: at most one promo feature, inside its window.
    {
        let feature = script.promo_feature.clone().filter(|f| !f.trim().is_empty());
        match feature {
            None => checks.push(check("promo_window", true, "no promo feature; clean clip".into())),
            Some(id) => match pack::promo_feature(ctx, &id) {
                Err(_) => checks.push(check("promo_window", false, format!("promo_feature `{id}` is not in config/promo_features.json"))),
                Ok(_) => {
                    let window = script.promo_window.clone().unwrap_or_default();
                    if window.len() != 2 {
                        checks.push(check("promo_window", false, format!("promo_feature `{id}` has no [start, end] window")));
                    } else {
                        let (ws, we) = (window[0], window[1]);
                        let promo_beats: Vec<usize> = script
                            .beats
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| b.kind == "product_broll")
                            .map(|(i, _)| i)
                            .collect();
                        let mut ok = !promo_beats.is_empty();
                        let mut detail = if promo_beats.is_empty() { "no product_broll beat for the promo".to_string() } else { format!("promo beats at {:?}", promo_beats.iter().map(|i| i + 1).collect::<Vec<_>>()) };
                        for i in &promo_beats {
                            let b = &script.beats[*i];
                            if b.t_start < ws - 0.01 || b.t_end > we + 0.01 {
                                ok = false;
                                detail.push_str(&format!("; beat {} spans {:.1}-{:.1}s, outside the promo window {:.0}-{:.0}s", i + 1, b.t_start, b.t_end, ws, we));
                            }
                        }
                        // The window must sit at the end of the clip (the draft: last 7-10s).
                        let tail = dur - ws;
                        if tail < 6.0 || tail > 11.0 {
                            ok = false;
                            detail.push_str(&format!("; promo window starts {tail:.1}s before the end, expected 7-10s"));
                        }
                        checks.push(check("promo_window", ok, detail));
                    }
                }
            },
        }
    }

    // 4. Banned claims / disclaimers unless the pack allows them.
    {
        let allow = character.generation_defaults.get("allow_claims").and_then(Value::as_bool).unwrap_or(false);
        let mut hits = Vec::new();
        for b in &script.beats {
            let all = format!("{} {}", b.vo.clone().unwrap_or_default(), b.on_screen.clone().unwrap_or_default()).to_lowercase();
            for p in BANNED_PHRASES {
                // Single-word phrases match whole words only, so "cure" does
                // not false-positive on "secure".
                let found = if p.contains(' ') {
                    all.contains(p)
                } else {
                    all.split(|c: char| !c.is_alphanumeric() && c != '#').any(|w| w == *p)
                };
                if found && !hits.contains(&p.to_string()) {
                    hits.push(p.to_string());
                }
            }
        }
        let ok = allow || hits.is_empty();
        checks.push(check("claims", ok, if allow { "pack allows claim wording".into() } else if hits.is_empty() { "no unflagged claim wording".into() } else { format!("found: {}", hits.join(", ")) }));
    }

    // 5. Character reference check: any generated visual carries hero_scene, face_lock and look_id.
    {
        let hero = character.references.get("hero_scene").and_then(Value::as_str).unwrap_or("");
        let face = character.references.get("face_lock").and_then(Value::as_str).unwrap_or("");
        let generated: Vec<&GenLog> = log.iter().filter(|g| g.generated).collect();
        let mut ok = true;
        let mut problems = Vec::new();
        for g in &generated {
            let has_hero = g.references.iter().any(|r| r == hero);
            let has_face = g.references.iter().any(|r| r == face);
            let has_look = g.look_id.as_deref() == Some(script.look_id.as_str());
            if !has_hero || !has_face || !has_look {
                ok = false;
                problems.push(format!("beat {}: hero={has_hero} face={has_face} look={has_look}", g.beat + 1));
            }
        }
        checks.push(check(
            "identity_references",
            ok,
            if generated.is_empty() {
                "no generated visuals in this run (local preview); nothing to check".into()
            } else if problems.is_empty() {
                format!("{} generated visual(s) carried hero_scene + face_lock + look `{}`", generated.len(), script.look_id)
            } else {
                problems.join("; ")
            },
        ));
    }

    // 6. Collage guard: every whitelisted reference is a pack ref or a studio asset.
    {
        let root = pack::packs_root(ctx);
        // Canonicalize the two allowed roots once, not per reference.
        let allowed_dirs: Vec<std::path::PathBuf> = [root.join("characters").join(&character.id), root.join("assets")]
            .into_iter()
            .filter_map(|d| d.canonicalize().ok())
            .collect();
        let mut bad = Vec::new();
        for g in log {
            for r in &g.references {
                let rp = pack::ref_path(ctx, &character.id, r);
                let rp = rp.canonicalize().unwrap_or(rp);
                if !allowed_dirs.iter().any(|d| rp.starts_with(d)) {
                    bad.push(r.clone());
                }
            }
        }
        checks.push(check(
            "collage_guard",
            bad.is_empty(),
            if bad.is_empty() { format!("{} reference image(s), all from the pack refs or assets", log.iter().map(|g| g.references.len()).sum::<usize>()) } else { format!("references outside the pack: {}", bad.join(", ")) },
        ));
    }

    let all_ok = checks.iter().all(|c| c["ok"].as_bool().unwrap_or(false));
    json!({"ok": all_ok, "checks": checks, "duration": dur})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_overlap_matches_rewording() {
        let o = hook_overlap("People hate Happy Place and I need you to hear me out.", "People hate Happy Place. Hear me out.");
        assert!(o >= 0.7, "{o}");
        let o2 = hook_overlap("POV: You finish Normal People, feel weirdly calm", "Which side are you on?");
        assert!(o2 < 0.3, "{o2}");
    }
}
