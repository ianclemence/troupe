//! The browser.* capabilities: a built-in browser agent over agent-browser.
//!
//! The surface mirrors devd's browser capabilities: open/navigate, back,
//! forward, reload, snapshot, click, type, key, scroll, hover, screenshot,
//! text, status, close. Each is one short agent-browser command; the browser
//! stays open between calls and is a private instance under the troupe home.

use serde::Deserialize;
use serde_json::json;
use schemars::JsonSchema;

use troupe_core::{Effect, Outcome, Plan, Registry, Result, Tier};

use crate::{binary, run, validate_url};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenArgs {
    /// URL or domain to open, e.g. `https://example.com`.
    pub url: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Empty {}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ClickArgs {
    /// A ref from the last snapshot (`@e3`), or a CSS/text selector.
    pub target: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TypeArgs {
    /// A ref from the last snapshot, or a selector; omitted types into focus.
    pub target: Option<String>,
    /// The text to type.
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct KeyArgs {
    /// Key name to press, e.g. `Enter`, `Tab`, `Escape`, `Control+a`.
    pub key: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScrollArgs {
    /// Direction: `up`, `down`, `left` or `right`.
    pub direction: Option<String>,
    /// Pixels to scroll.
    pub pixels: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HoverArgs {
    /// A ref from the last snapshot or a selector.
    pub target: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScreenshotArgs {
    /// Output file path (PNG). Defaults to a file in the outputs folder.
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EvalArgs {
    /// JavaScript expression to evaluate in the page and return the result as data.
    pub expression: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ViewportArgs {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TabArgs {
    /// `new`, `list`, `close` or a tab number to focus.
    #[serde(default, deserialize_with = "string_or_int")]
    pub action: Option<String>,
    /// URL for a new tab.
    pub url: Option<String>,
}

/// Accept `action=2` (the CLI parses an unquoted number as an integer) as well
/// as `action=close`. The schema still advertises a string; the JSON object
/// form `{"action": 2}` is accepted too.
fn string_or_int<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) => Some(s),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        Some(other) => Some(other.to_string()),
    })
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<OpenArgs>("browser.open", "Open a URL in the browser")
        .description("Starts (or reuses) the private browser and opens a URL. Pages may be public or a local server.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Open {}", a.url))),
            |ctx, a| {
                validate_url(&a.url)?;
                let out = run(ctx, &["open", &a.url])?;
                Ok(Outcome::with_data(format!("opened {}", a.url), json!({"url": a.url, "output": out})))
            },
        )?;

    registry
        .define::<OpenArgs>("browser.navigate", "Navigate the browser to a URL")
        .description("Navigates the open browser to a URL. Same as browser.open for an already-open page.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Navigate to {}", a.url))),
            |ctx, a| {
                validate_url(&a.url)?;
                let out = run(ctx, &["open", &a.url])?;
                Ok(Outcome::with_data(format!("navigated to {}", a.url), json!({"url": a.url, "output": out})))
            },
        )?;

    for (id, summary, arg, label) in [
        ("browser.back", "Go back in browser history", "back", "went back"),
        ("browser.forward", "Go forward in browser history", "forward", "went forward"),
        ("browser.reload", "Reload the current page", "reload", "reloaded"),
    ] {
        registry
            .define::<Empty>(id, summary)
            .description("A browser history / reload command on the open page.")
            .group("browser")
            .tier(Tier::Exec)
            .effect(Effect::Process)
            .agent_safe()
            .handlers(
                move |_, _| Ok(Plan::new(summary)),
                move |ctx, _| {
                    let out = run(ctx, &[arg])?;
                    Ok(Outcome::with_data(label, json!({"output": out})))
                },
            )?;
    }

    registry
        .define::<Empty>("browser.snapshot", "Read the page as a ref-annotated tree")
        .description("Returns the current page as compact text with an `@eN` ref for each interactive element. Use the refs with browser.click / browser.type; take a new snapshot after the page changes.")
        .group("browser")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Take a page snapshot")),
            |ctx, _| {
                let out = run(ctx, &["snapshot", "-i"])?;
                Ok(Outcome::with_data("page snapshot", json!({"snapshot": out})))
            },
        )?;

    registry
        .define::<ClickArgs>("browser.click", "Click an element")
        .description("Clicks an element by ref from the last snapshot (`@e3`) or by a CSS/text selector.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Click {}", a.target))),
            |ctx, a| {
                let out = run(ctx, &["click", &a.target])?;
                Ok(Outcome::with_data(format!("clicked {}", a.target), json!({"target": a.target, "output": out})))
            },
        )?;

    registry
        .define::<TypeArgs>("browser.type", "Type into an input")
        .description("Types text into a ref (`@e3`) or selector, or into the focused input when the target is omitted.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Type {} characters", a.text.chars().count()))),
            |ctx, a| {
                let out = match &a.target {
                    Some(t) => run(ctx, &["fill", t, &a.text])?,
                    None => run(ctx, &["keyboard", "type", &a.text])?,
                };
                Ok(Outcome::with_data("typed", json!({"output": out})))
            },
        )?;

    registry
        .define::<KeyArgs>("browser.key", "Press a key")
        .description("Presses a key on the open page, e.g. `Enter`, `Tab`, `Escape` or `Control+a`.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Press {}", a.key))),
            |ctx, a| {
                let out = run(ctx, &["press", &a.key])?;
                Ok(Outcome::with_data(format!("pressed {}", a.key), json!({"output": out})))
            },
        )?;

    registry
        .define::<ScrollArgs>("browser.scroll", "Scroll the page")
        .description("Scrolls the page up, down, left or right by a number of pixels.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Scroll the page")),
            |ctx, a| {
                let dir = a.direction.clone().unwrap_or_else(|| "down".into());
                let px = a.pixels.unwrap_or(600).to_string();
                let out = run(ctx, &["scroll", &dir, &px])?;
                Ok(Outcome::with_data(format!("scrolled {dir}"), json!({"output": out})))
            },
        )?;

    registry
        .define::<HoverArgs>("browser.hover", "Hover an element")
        .description("Hovers over a ref from the last snapshot or a selector.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Hover {}", a.target))),
            |ctx, a| {
                let out = run(ctx, &["hover", &a.target])?;
                Ok(Outcome::with_data(format!("hovered {}", a.target), json!({"output": out})))
            },
        )?;

    registry
        .define::<ScreenshotArgs>("browser.screenshot", "Take a screenshot")
        .description("Saves a PNG of the current page to the outputs folder. The file is the evidence the page rendered.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Take a screenshot")),
            |ctx, a| {
                // Screenshots stay inside the outputs folder: an agent-chosen
                // absolute path must not write over arbitrary files.
                let outputs = ctx.paths.outputs();
                let _ = std::fs::create_dir_all(&outputs);
                let candidate = match &a.path {
                    Some(p) if std::path::Path::new(p).is_absolute() => std::path::PathBuf::from(p),
                    Some(p) => outputs.join(p),
                    None => outputs.join(format!("browser_{}.png", uuid::Uuid::new_v4().simple())),
                };
                if candidate.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                    return Err(troupe_core::TroupeError::invalid("screenshot path must stay inside the outputs folder (no `..`)"));
                }
                let out_root = outputs.canonicalize().unwrap_or_else(|_| outputs.clone());
                let inside = candidate.parent().map(|parent| {
                    let abs = if parent.is_absolute() { parent.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(parent) };
                    abs.starts_with(&out_root) || abs == out_root
                }).unwrap_or(false);
                if !inside {
                    return Err(troupe_core::TroupeError::invalid(format!(
                        "screenshot path `{}` is outside the outputs folder `{}`",
                        candidate.display(), out_root.display()
                    )));
                }
                let path = candidate.to_string_lossy().to_string();
                let out = run(ctx, &["screenshot", &path])?;
                Ok(Outcome::with_data("screenshot saved", json!({"path": path, "output": out})))
            },
        )?;

    registry
        .define::<Empty>("browser.text", "Read the page's visible text")
        .description("Returns the visible text content of the current page.")
        .group("browser")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Read the page text")),
            |ctx, _| {
                let out = run(ctx, &["get", "text", "body"])?;
                Ok(Outcome::with_data("page text", json!({"text": out})))
            },
        )?;

    registry
        .define::<Empty>("browser.console", "Read the browser console errors")
        .description("Returns the console errors of the current page, if any.")
        .group("browser")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Read browser console errors")),
            |ctx, _| {
                let out = run(ctx, &["errors"]).unwrap_or_default();
                Ok(Outcome::with_data("console errors", json!({"errors": out})))
            },
        )?;

    registry
        .define::<Empty>("browser.status", "Report the browser's state")
        .description("Reports whether agent-browser is installed and what browser it will use.")
        .group("browser")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Report browser status")),
            |ctx, _| {
                let bin = binary(ctx).map(|b| b.to_string_lossy().to_string());
                let doctor = run(ctx, &["doctor"]).unwrap_or_else(|e| e.to_string());
                Ok(Outcome::with_data(
                    if bin.is_some() { "agent-browser is installed" } else { "agent-browser is not installed" },
                    json!({"installed": bin.is_some(), "binary": bin, "doctor": doctor.lines().take(12).collect::<Vec<_>>().join("\n")}),
                ))
            },
        )?;

    registry
        .define::<EvalArgs>("browser.evaluate", "Run JavaScript in the page")
        .description("Evaluates a JavaScript expression in the page and returns its value as data. Use it to read a value the accessibility snapshot does not show; prefer browser.click for acting.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Evaluate JavaScript in the page")),
            |ctx, a| {
                let out = run(ctx, &["eval", &a.expression])?;
                Ok(Outcome::with_data("evaluated", json!({"result": out})))
            },
        )?;

    registry
        .define::<ViewportArgs>("browser.viewport", "Set the browser viewport size")
        .description("Sets the page viewport to a width and height in pixels, e.g. 1280x800 or a phone size.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Set viewport {}x{}", a.width, a.height))),
            |ctx, a| {
                let w = a.width.to_string();
                let h = a.height.to_string();
                let out = run(ctx, &["viewport", &w, &h])?;
                Ok(Outcome::with_data(format!("viewport {}x{}", a.width, a.height), json!({"output": out})))
            },
        )?;

    registry
        .define::<TabArgs>("browser.tabs", "Manage browser tabs")
        .description("Lists tabs, opens a new tab (optionally at a URL), closes it, or focuses a tab by number (`action`: `list`, `new`, `close` or a number).")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Browser tabs: {}", a.action.clone().unwrap_or_else(|| "list".into())))),
            |ctx, a| {
                let action = a.action.clone().unwrap_or_else(|| "list".into());
                let out = match action.as_str() {
                    "new" => match &a.url {
                        Some(u) => run(ctx, &["tab", "new", u])?,
                        None => run(ctx, &["tab", "new"])?,
                    },
                    other => run(ctx, &["tab", other])?,
                };
                Ok(Outcome::with_data(format!("tabs: {action}"), json!({"output": out})))
            },
        )?;

    registry
        .define::<Empty>("browser.close", "Close the browser")
        .description("Closes the browser session.")
        .group("browser")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Close the browser")),
            |ctx, _| {
                let out = run(ctx, &["close"])?;
                Ok(Outcome::with_data("browser closed", json!({"output": out})))
            },
        )?;

    Ok(())
}
