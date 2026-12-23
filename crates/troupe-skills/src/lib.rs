//! troupe-skills: the built-in skills and the skills.* capabilities.
//!
//! A skill is a Markdown document with a small YAML frontmatter: a name, a
//! description that says when to use it, and a body of instructions. Built-in
//! skills ship inside the binary; user skills are read from
//! `<troupe home>/skills/<name>/SKILL.md`.

use serde_json::Value;
use troupe_core::{Ctx, Registry, Result, TroupeError};

pub mod caps;
pub mod hook_formats;
pub mod hooks_store;

/// One parsed skill.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub body: String,
    /// `builtin` or `user`.
    pub source: String,
    /// Optional hint for the arguments, from the frontmatter.
    pub argument_hint: Option<String>,
}

/// The built-in skills, embedded in the binary at compile time.
const BUILTIN: &[(&str, &str)] = &[
    ("ugc-reel", include_str!("../skills/ugc-reel/SKILL.md")),
    ("identity", include_str!("../skills/identity/SKILL.md")),
    ("hook-variants", include_str!("../skills/hook-variants/SKILL.md")),
    ("publish", include_str!("../skills/publish/SKILL.md")),
    ("generate", include_str!("../skills/generate/SKILL.md")),
    ("product-photoshoot", include_str!("../skills/product-photoshoot/SKILL.md")),
    ("faceless-video", include_str!("../skills/faceless-video/SKILL.md")),
    ("browser", include_str!("../skills/browser/SKILL.md")),
    ("brandkit", include_str!("../skills/brandkit/SKILL.md")),
    ("youtube-thumbnail", include_str!("../skills/youtube-thumbnail/SKILL.md")),
    ("marketplace-cards", include_str!("../skills/marketplace-cards/SKILL.md")),
    ("prompt-guide", include_str!("../skills/prompt-guide/SKILL.md")),
    ("production-team", include_str!("../skills/production-team/SKILL.md")),
    ("microdrama", include_str!("../skills/microdrama/SKILL.md")),
    ("mini-studio", include_str!("../skills/mini-studio/SKILL.md")),
    ("edit-tools", include_str!("../skills/edit-tools/SKILL.md")),
    ("mcp-client", include_str!("../skills/mcp-client/SKILL.md")),
    ("templates", include_str!("../skills/templates/SKILL.md")),
];

/// Parse a SKILL.md: a YAML frontmatter between `---` lines, then the body.
pub fn parse_skill(text: &str) -> Result<Skill> {
    let trimmed = text.trim_start();
    let (front, body) = if let Some(rest) = trimmed.strip_prefix("---") {
        let rest = rest.trim_start_matches(['\r', '\n']);
        match rest.find("\n---") {
            Some(idx) => {
                let front = &rest[..idx];
                let after = &rest[idx + 4..];
                let body = after.trim_start_matches(['\r', '\n']);
                (front, body)
            }
            None => ("", trimmed),
        }
    } else {
        ("", trimmed)
    };

    let (name, description, argument_hint) = if front.is_empty() {
        (String::new(), String::new(), None)
    } else {
        let fm: serde_yaml::Value =
            serde_yaml::from_str(front).map_err(|e| TroupeError::invalid(format!("bad frontmatter: {e}")))?;
        let get = |k: &str| fm.get(k).and_then(|v| v.as_str()).map(str::to_string);
        (
            get("name").unwrap_or_default(),
            get("description").unwrap_or_default(),
            get("argument-hint"),
        )
    };
    if name.is_empty() {
        return Err(TroupeError::invalid("skill frontmatter needs a `name`"));
    }
    Ok(Skill {
        name,
        description: description.trim().to_string(),
        body: body.trim().to_string(),
        source: "user".into(),
        argument_hint,
    })
}

/// List every skill: the built-in ones, then any user skills under
/// `<home>/skills/<name>/SKILL.md`. A user skill with the same name shadows the built-in.
pub fn list(ctx: &Ctx) -> Vec<Skill> {
    let mut skills: Vec<Skill> = BUILTIN
        .iter()
        .filter_map(|(_, text)| {
            let mut s = parse_skill(text).ok()?;
            s.source = "builtin".into();
            Some(s)
        })
        .collect();

    let dir = ctx.paths.root.join("skills");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path().join("SKILL.md");
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(mut s) = parse_skill(&text) {
                    s.source = "user".into();
                    skills.retain(|existing| existing.name != s.name);
                    skills.push(s);
                }
            }
        }
    }
    skills
}

/// Search skills by name and description.
pub fn search(ctx: &Ctx, query: &str) -> Vec<Skill> {
    let q = query.to_lowercase();
    list(ctx)
        .into_iter()
        .filter(|s| s.name.to_lowercase().contains(&q) || s.description.to_lowercase().contains(&q) || s.body.to_lowercase().contains(&q))
        .collect()
}

/// Register the skills.* capabilities.
pub fn register(registry: &mut Registry) -> Result<()> {
    caps::register(registry)
}

/// A skill's summary for a listing.
pub fn summary(s: &Skill) -> Value {
    serde_json::json!({
        "name": s.name,
        "description": s.description,
        "source": s.source,
        "argument_hint": s.argument_hint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_is_parsed_and_body_kept() {
        let s = parse_skill("---\nname: demo\ndescription: does a thing\nargument-hint: \"[x]\"\n---\n\n# Demo\n\nBody text.\n").unwrap();
        assert_eq!(s.name, "demo");
        assert_eq!(s.description, "does a thing");
        assert_eq!(s.argument_hint.as_deref(), Some("[x]"));
        assert!(s.body.starts_with("# Demo"));
        assert!(s.body.contains("Body text."));
    }

    #[test]
    fn a_skill_without_a_name_is_refused() {
        assert!(parse_skill("---\ndescription: x\n---\nbody").is_err());
    }

    #[test]
    fn every_builtin_skill_parses_and_has_a_description() {
        for (name, text) in BUILTIN {
            let s = parse_skill(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(&s.name, name);
            assert!(!s.description.is_empty(), "{name} has no description");
        }
    }

}
