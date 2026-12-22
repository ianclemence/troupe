//! Loading character packs, clip scripts and promo features from disk.
//!
//! Layout under the troupe home (or a repo root that holds the same folders):
//!   characters/<id>/character.json + refs/
//!   content/<character>/<clip>.json
//!   assets/...  (book covers, product UI loops, ...)
//!   config/promo_features.json
//!
//! A repo-level `characters/margo` pack ships with the source; on first use the
//! files are copied into the home so edits there win and the repo stays clean
//! for the user.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use troupe_core::{Ctx, Result, TroupeError};

use crate::identity::build_identity;
use crate::models::{self, Character, Script};

/// Built-in packs. Each entry is (relative path, contents). The repo copies
/// (characters/, content/, assets/, config/) are the canonical originals; these
/// embedded copies make a fresh home usable without a checkout.
pub const BUILTIN_FILES: &[(&str, &str)] = &[
    ("characters/margo/character.json", include_str!("../../../characters/margo/character.json")),
    ("characters/dev/character.json", include_str!("../../../characters/dev/character.json")),
    ("characters/_template/character.json", include_str!("../../../characters/_template/character.json")),
    // Demo second character (full pack with placeholder refs) proving a second
    // creator only needs a folder + JSON, no code.
    ("content/dev/mystery_01.json", include_str!("../../../content/dev/mystery_01.json")),
    ("content/margo/happy_place_01.json", include_str!("../../../content/margo/happy_place_01.json")),
    ("content/margo/normal_people_01.json", include_str!("../../../content/margo/normal_people_01.json")),
    ("content/_template.json", include_str!("../../../content/_template.json")),
    ("config/promo_features.json", include_str!("../../../config/promo_features.json")),
    ("config/providers.json", include_str!("../../../config/providers.json")),
];

/// Look up an embedded built-in file by its relative path.
pub fn builtin(rel: &str) -> Option<&'static str> {
    BUILTIN_FILES.iter().find(|(p, _)| *p == rel).map(|(_, body)| *body)
}

/// Where the pack library lives for this context: `TROUPE_PACKS_DIR` when set
/// (a checkout or another studio folder), else the current directory when it
/// holds a `characters/` folder (a checkout run from its root), else the troupe
/// home (where the shipped packs are seeded).
pub fn packs_root(ctx: &Ctx) -> PathBuf {
    if let Ok(dir) = std::env::var("TROUPE_PACKS_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let seeded = ctx.paths.root.join("characters").join("margo").join("character.json");
    if seeded.is_file() {
        return ctx.paths.root.clone();
    }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("characters").join("margo").join("character.json").is_file() {
            return cwd;
        }
    }
    ctx.paths.root.clone()
}

/// The placeholder reference stills shipped with the Margo pack (and their
/// nearest template names). They are honest placeholders: replace the files in
/// `characters/margo/refs/` with real photos to get identity-locked output.
pub const BUILTIN_BINARIES: &[(&str, &[u8])] = &[
    ("characters/margo/refs/hero_bookshop.png", include_bytes!("../../../characters/margo/refs/hero_bookshop.png")),
    ("characters/margo/refs/face_front.png", include_bytes!("../../../characters/margo/refs/face_front.png")),
    ("characters/margo/refs/3q_left.png", include_bytes!("../../../characters/margo/refs/3q_left.png")),
    ("characters/margo/refs/3q_right.png", include_bytes!("../../../characters/margo/refs/3q_right.png")),
    ("characters/margo/refs/profile.png", include_bytes!("../../../characters/margo/refs/profile.png")),
    ("characters/margo/refs/exp_serious.png", include_bytes!("../../../characters/margo/refs/exp_serious.png")),
    ("characters/margo/refs/exp_skeptical.png", include_bytes!("../../../characters/margo/refs/exp_skeptical.png")),
    ("characters/margo/refs/exp_smile.png", include_bytes!("../../../characters/margo/refs/exp_smile.png")),
    ("characters/margo/refs/exp_surprised.png", include_bytes!("../../../characters/margo/refs/exp_surprised.png")),
    ("characters/margo/refs/look1_knit.png", include_bytes!("../../../characters/margo/refs/look1_knit.png")),
    ("characters/margo/refs/look2_shirt.png", include_bytes!("../../../characters/margo/refs/look2_shirt.png")),
    ("characters/margo/refs/look3_striped.png", include_bytes!("../../../characters/margo/refs/look3_striped.png")),
    // Placeholder book b-roll and product UI loops (replace with real covers /
    // screen recordings; the files are shipped so the preview run is complete).
    ("characters/dev/refs/hero_study.png", include_bytes!("../../../characters/dev/refs/hero_study.png")),
    ("characters/dev/refs/face_front.png", include_bytes!("../../../characters/dev/refs/face_front.png")),
    ("characters/dev/refs/look1_jacket.png", include_bytes!("../../../characters/dev/refs/look1_jacket.png")),
    ("characters/dev/refs/exp_serious.png", include_bytes!("../../../characters/dev/refs/exp_serious.png")),
    ("assets/books/happy_place.png", include_bytes!("../../../assets/books/happy_place.png")),
    ("assets/books/normal_people.png", include_bytes!("../../../assets/books/normal_people.png")),
    ("assets/books/silent_patient.png", include_bytes!("../../../assets/books/silent_patient.png")),
    ("assets/products/kindlebox_spoiler_lock.mp4", include_bytes!("../../../assets/products/kindlebox_spoiler_lock.mp4")),
    ("assets/products/kindlebox_vote.mp4", include_bytes!("../../../assets/products/kindlebox_vote.mp4")),
    ("assets/products/kindlebox_pace.mp4", include_bytes!("../../../assets/products/kindlebox_pace.mp4")),
    ("assets/products/kindlebox_passages.mp4", include_bytes!("../../../assets/products/kindlebox_passages.mp4")),
    ("assets/products/kindlebox_discussions.mp4", include_bytes!("../../../assets/products/kindlebox_discussions.mp4")),
    ("assets/products/kindlebox_overlap.mp4", include_bytes!("../../../assets/products/kindlebox_overlap.mp4")),
    ("assets/products/kindlebox_highlights.mp4", include_bytes!("../../../assets/products/kindlebox_highlights.mp4")),
];

/// Write the built-in pack files into the packs root when missing. Never
/// overwrites a file the user already has.
pub fn seed_builtins(root: &Path) -> Result<usize> {
    let mut written = 0;
    let mut write = |rel: &str, body: &[u8]| -> Result<()> {
        let dest = root.join(rel);
        if dest.exists() {
            return Ok(());
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", parent.display())))?;
        }
        std::fs::write(&dest, body).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", dest.display())))?;
        written += 1;
        Ok(())
    };
    for (rel, body) in BUILTIN_FILES {
        write(rel, body.as_bytes())?;
    }
    for (rel, body) in BUILTIN_BINARIES {
        write(rel, body)?;
    }
    Ok(written)
}

/// Resolve a path found in a pack relative to the pack root.
pub fn asset_path(ctx: &Ctx, rel: &str) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        packs_root(ctx).join(rel)
    }
}

/// Resolve a reference path (`refs/...`) inside a character's own folder.
pub fn ref_path(ctx: &Ctx, character_id: &str, rel: &str) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let in_pack = packs_root(ctx).join("characters").join(character_id).join(rel);
    if in_pack.is_file() {
        in_pack
    } else {
        packs_root(ctx).join(rel)
    }
}

/// Load `characters/<id>/character.json` as a raw JSON value.
pub fn load_character_value(ctx: &Ctx, id: &str) -> Result<Value> {
    let root = packs_root(ctx);
    let path = root.join("characters").join(id).join("character.json");
    if !path.is_file() {
        return Err(TroupeError::not_found(format!("no character pack `{id}` (looked in {})", path.display())));
    }
    models::read_json(&path)
}

/// Load a typed character pack.
pub fn load_character(ctx: &Ctx, id: &str) -> Result<Character> {
    models::parse_character(&load_character_value(ctx, id)?)
}

/// Every directory under `characters/` that holds a character.json.
pub fn list_characters(ctx: &Ctx) -> Result<Vec<Value>> {
    let root = packs_root(ctx);
    let dir = root.join("characters");
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(out) };
    let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    dirs.sort();
    for d in dirs {
        let f = d.join("character.json");
        if !f.is_file() {
            continue;
        }
        match models::read_json(&f) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let looks = v.get("looks").and_then(Value::as_object).map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
                let refs_dir = d.join("refs");
                let refs_present = count_files(&refs_dir);
                let errors = models::validate_character(&v);
                out.push(json!({
                    "id": id,
                    "dir": d.display().to_string(),
                    "display_name": v.get("display_name").cloned().unwrap_or(Value::Null),
                    "niche": v.get("niche").cloned().unwrap_or(Value::Null),
                    "looks": looks,
                    "refs_present": refs_present,
                    "valid": errors.is_empty(),
                    "errors": errors,
                }));
            }
            Err(e) => out.push(json!({"id": d.file_name().and_then(|s| s.to_str()).unwrap_or(""), "valid": false, "errors": [e.to_string()]})),
        }
    }
    Ok(out)
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.path().is_file()).count()).unwrap_or(0)
}

/// Load the character.json of a pack by id together with its resolved references.
pub fn load_character_full(ctx: &Ctx, id: &str) -> Result<Value> {
    let v = load_character_value(ctx, id)?;
    let dir = packs_root(ctx).join("characters").join(id);
    let mut refs = Vec::new();
    collect_reference_files(&dir.join("refs"), &mut refs);
    refs.sort();
    Ok(json!({
        "id": id,
        "dir": dir.display().to_string(),
        "character": v,
        "ref_files": refs.iter().map(|p| p.strip_prefix(&dir).unwrap_or(p).display().to_string()).collect::<Vec<_>>(),
    }))
}

fn collect_reference_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_reference_files(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

/// Load a clip script by id: `content/<character>/<id>.json`, or a path.
pub fn load_script_value(ctx: &Ctx, character: Option<&str>, id: &str) -> Result<Value> {
    let root = packs_root(ctx);
    let p = Path::new(id);
    if p.is_file() {
        return models::read_json(p);
    }
    let content = root.join("content");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(ch) = character {
        candidates.push(content.join(ch).join(format!("{id}.json")));
    }
    if let Ok(rd) = std::fs::read_dir(&content) {
        for d in rd.flatten() {
            let p = d.path();
            if p.is_dir() {
                candidates.push(p.join(format!("{id}.json")));
            } else if p.file_name().and_then(|s| s.to_str()) == Some(&format!("{id}.json")) {
                candidates.push(p);
            }
        }
    }
    for c in &candidates {
        if c.is_file() {
            return models::read_json(c);
        }
    }
    // Fall back to matching the script's own `id` field (the file name and the
    // clip id may differ, e.g. content/margo/happy_place_01.json with id
    // margo_happy_place_01).
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(ch) = character {
        dirs.push(content.join(ch));
    } else if let Ok(rd) = std::fs::read_dir(&content) {
        for d in rd.flatten() {
            if d.path().is_dir() {
                dirs.push(d.path());
            }
        }
    }
    dirs.sort();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json")).collect();
        files.sort();
        for f in files {
            if let Ok(v) = models::read_json(&f) {
                if v.get("id").and_then(Value::as_str) == Some(id) {
                    return Ok(v);
                }
            }
        }
    }
    Err(TroupeError::not_found(format!("no script `{id}` (looked in {})", content.display())))
}

/// Every script under `content/`, optionally filtered to one character.
pub fn list_scripts(ctx: &Ctx, character: Option<&str>) -> Result<Vec<Value>> {
    let root = packs_root(ctx);
    let content = root.join("content");
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&content) else { return Ok(out) };
    let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    dirs.sort();
    for d in dirs {
        if d.is_file() {
            if d.file_name().and_then(|s| s.to_str()) == Some("_template.json") {
                continue;
            }
            if let Ok(v) = models::read_json(&d) {
                if character.map(|c| v.get("character_id").and_then(Value::as_str) == Some(c)).unwrap_or(true) {
                    out.push(script_listing(&v, &d));
                }
            }
            continue;
        }
        let ch = d.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        if let Some(filter) = character {
            if ch != filter {
                continue;
            }
        }
        let Ok(inner) = std::fs::read_dir(&d) else { continue };
        let mut files: Vec<PathBuf> = inner.filter_map(|e| e.ok().map(|e| e.path())).collect();
        files.sort();
        for f in files {
            if f.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(v) = models::read_json(&f) {
                out.push(script_listing(&v, &f));
            }
        }
    }
    Ok(out)
}

fn script_listing(v: &Value, path: &Path) -> Value {
    let s = models::parse_script(v).ok();
    let errors = models::validate_script(v);
    let beats = v.get("beats").and_then(Value::as_array).cloned().unwrap_or_default();
    json!({
        "id": v.get("id").cloned().unwrap_or(Value::Null),
        "character_id": v.get("character_id").cloned().unwrap_or(Value::Null),
        "look_id": v.get("look_id").cloned().unwrap_or(Value::Null),
        "hook_format": v.get("hook_format").cloned().unwrap_or(Value::Null),
        "promo_feature": v.get("promo_feature").cloned().unwrap_or(Value::Null),
        "target_duration": v.get("target_duration").cloned().unwrap_or(Value::Null),
        "beats": beats.len(),
        "duration": s.as_ref().and_then(|s| s.beats.last().map(|b| b.t_end)),
        "path": path.display().to_string(),
        "valid": errors.is_empty(),
        "errors": errors,
    })
}

/// Resolve the identity for a script's look (with an optional expression).
pub fn resolve_for_script(ctx: &Ctx, script: &Script, expression: Option<&str>) -> Result<Value> {
    let c = load_character(ctx, &script.character_id)?;
    build_identity(&c, &script.look_id, expression).map_err(TroupeError::invalid)
}

/// Promo features config: `config/promo_features.json`, each entry has
/// `ui_asset`, `vo_template` and `on_screen`, optionally `product`.
pub fn promo_features(ctx: &Ctx) -> Result<Value> {
    let root = packs_root(ctx);
    let path = root.join("config").join("promo_features.json");
    if !path.is_file() {
        return Ok(json!({"features": {}}));
    }
    models::read_json(&path)
}

/// Resolve a promo feature by id. `Err(NotFound)` when the config has none.
pub fn promo_feature(ctx: &Ctx, id: &str) -> Result<Value> {
    let all = promo_features(ctx)?;
    let map = all.get("features").and_then(Value::as_object).and_then(|m| m.get(id).cloned());
    let map = map.or_else(|| all.as_object().and_then(|m| m.get(id).cloned())).filter(|v| v.is_object());
    map.ok_or_else(|| TroupeError::not_found(format!("no promo feature `{id}` in config/promo_features.json")))
}

/// Providers config: `config/providers.json` (or `{}`). Per beat type it gives
/// provider/model/cost hints used by the router.
pub fn providers(ctx: &Ctx) -> Result<Value> {
    let root = packs_root(ctx);
    let path = root.join("config").join("providers.json");
    if !path.is_file() {
        return Ok(json!({}));
    }
    models::read_json(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use troupe_core::{Actor, Paths, Settings, Store, Surface};

    fn test_ctx(dir: &Path) -> Ctx {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let paths = Arc::new(Paths::rooted(dir));
        let settings = Arc::new(Settings::default());
        Ctx::new(store, paths, settings, Actor::human(Surface::Cli), Surface::Cli)
    }

    #[test]
    fn builtins_seed_into_a_fresh_home_and_do_not_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let written = seed_builtins(root).unwrap();
        assert!(written >= 5, "seed wrote {written}");
        assert!(root.join("characters/margo/character.json").is_file());
        // Editing a seeded file: a second seed must not clobber it.
        let p = root.join("characters/margo/character.json");
        let mut t = std::fs::read_to_string(&p).unwrap();
        t.push_str("\n");
        std::fs::write(&p, "{\"id\":\"margo\",\"display_name\":\"Edited\"}").unwrap();
        seed_builtins(root).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().contains("Edited"));
    }

    #[test]
    fn the_shipped_margo_pack_is_valid_and_listed() {
        let dir = tempfile::tempdir().unwrap();
        seed_builtins(dir.path()).unwrap();
        let ctx = test_ctx(dir.path());
        assert_eq!(packs_root(&ctx), dir.path());
        // The seeded home has the full pack: character.json, scripts and the
        // placeholder reference stills.
        let v = load_character_value(&ctx, "margo").unwrap();
        assert_eq!(v["id"], "margo");
        assert!(models::validate_character(&v).is_empty(), "{:?}", models::validate_character(&v));
        for name in ["hero_bookshop.png", "face_front.png", "look1_knit.png", "exp_serious.png"] {
            assert!(dir.path().join("characters/margo/refs").join(name).is_file(), "missing {name}");
        }
        let chars = list_characters(&ctx).unwrap();
        assert!(chars.iter().any(|c| c["id"] == "margo"));
    }

    #[test]
    fn the_shipped_scripts_validate_against_the_pack() {
        let dir = tempfile::tempdir().unwrap();
        seed_builtins(dir.path()).unwrap();
        let ctx = test_ctx(dir.path());
        let scripts = list_scripts(&ctx, Some("margo")).unwrap();
        assert!(!scripts.is_empty(), "seeded scripts should be listed");
        assert!(scripts.iter().all(|s| s["valid"] == true), "{scripts:?}");
        // Loadable by internal id as well as by file name.
        let by_id = load_script_value(&ctx, None, "margo_happy_place_01").unwrap();
        assert_eq!(by_id["id"], "margo_happy_place_01");
    }
}
