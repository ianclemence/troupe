//! troupe-browser: the built-in browser agent.
//!
//! It wraps the `agent-browser` CLI (a native Rust browser driver that uses
//! Chrome over CDP with accessibility-tree snapshots and `@eN` element refs).
//! Each capability is one short command: open, snapshot, click, type,
//! screenshot, text, close. The browser stays open between commands, so an
//! agent can act on a ref, re-read the page and continue.
//!
//! Where the binary lives: `AGENT_BROWSER_BIN` if set, otherwise `agent-browser`
//! on `PATH`, otherwise a bundled copy under `<troupe home>/browser/`.

use std::path::PathBuf;
use std::process::Command;

use troupe_core::{Ctx, Result, TroupeError};

pub mod caps;

/// Where the browser binary is.
pub fn binary(ctx: &Ctx) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AGENT_BROWSER_BIN") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    // A copy installed under the troupe home.
    let bundled = ctx.paths.root.join("browser").join(if cfg!(windows) { "agent-browser.exe" } else { "agent-browser" });
    if bundled.is_file() {
        return Some(bundled);
    }
    // The troupe checkout's local tools, where `install.sh` / setup puts it.
    for candidate in local_tools_candidates() {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    // On PATH.
    let name = if cfg!(windows) { "agent-browser.exe" } else { "agent-browser" };
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

/// Places the troupe checkout's setup script installs agent-browser into.
fn local_tools_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // target/debug/troupe.exe -> walk up to the checkout root.
        let mut dir = exe.parent().map(PathBuf::from);
        for _ in 0..5 {
            let Some(d) = dir else { break };
            out.push(d.join(".tools").join("npm-global").join("node_modules").join("agent-browser").join("bin").join(bin_name()));
            out.push(d.join(".tools").join("npm-global").join(bin_name()));
            dir = d.parent().map(PathBuf::from);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join(".tools").join("npm-global").join("node_modules").join("agent-browser").join("bin").join(bin_name()));
    }
    out
}

fn bin_name() -> &'static str {
    if cfg!(windows) { "agent-browser-win32-x64.exe" } else { "agent-browser" }
}

/// The checkout's `.tools/agent-browser-home`, where setup installed Chrome
/// for Testing. It is the home agent-browser should see so it finds its browser.
fn local_browser_home() -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(PathBuf::from);
        for _ in 0..5 {
            let Some(d) = dir else { break };
            roots.push(d.to_path_buf());
            dir = d.parent().map(PathBuf::from);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    roots
        .into_iter()
        .map(|r| r.join(".tools").join("agent-browser-home"))
        .find(|p| p.join(".agent-browser").is_dir())
}

/// The environment a browser command runs with: the user's profile and temp
/// are pointed inside the troupe home so a sandboxed session can create a
/// Chrome profile, and Chrome is told not to use its own sandbox where the
/// host denies it.
pub fn browser_env(ctx: &Ctx) -> Vec<(String, String)> {
    // Prefer an explicit AGENT_BROWSER_HOME (set by the setup script, where
    // Chrome for Testing was installed), else a browser-home under the troupe
    // checkout's .tools, else one under the troupe home.
    let home = std::env::var_os("AGENT_BROWSER_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(local_browser_home)
        .unwrap_or_else(|| ctx.paths.root.join("browser-home"));
    let tmp = ctx.paths.root.join("browser-tmp");
    let _ = std::fs::create_dir_all(&home);
    let _ = std::fs::create_dir_all(&tmp);
    let home_s = home.to_string_lossy().to_string();
    let tmp_s = tmp.to_string_lossy().to_string();
    vec![
        ("USERPROFILE".into(), home_s.clone()),
        ("HOME".into(), home_s),
        ("TEMP".into(), tmp_s.clone()),
        ("TMP".into(), tmp_s),
    ]
}

/// Run one agent-browser command and return its stdout as a string.
pub fn run(ctx: &Ctx, args: &[&str]) -> Result<String> {
    let bin = binary(ctx).ok_or_else(|| {
        TroupeError::unsupported(
            "agent-browser is not installed: put `agent-browser` on PATH, or set AGENT_BROWSER_BIN, or place it at <troupe home>/browser/agent-browser(.exe)",
        )
    })?;
    let mut cmd = Command::new(&bin);
    // The local browser needs Chrome's own sandbox disabled on hosts that deny
    // it process access; agent-browser forwards this flag to Chrome.
    if std::env::var_os("TROUPE_BROWSER_NO_SANDBOX").is_some() || cfg!(windows) {
        cmd.arg("--args").arg("--no-sandbox");
    }
    cmd.args(args);
    for (k, v) in browser_env(ctx) {
        cmd.env(k, v);
    }
    let output = cmd
        .output()
        .map_err(|e| TroupeError::provider(format!("cannot run agent-browser: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(TroupeError::provider(if stderr.trim().is_empty() { stdout } else { format!("{}\n{stderr}", stdout.trim()) }));
    }
    Ok(stdout.trim().to_string())
}

/// Register the browser.* capabilities.
pub fn register(registry: &mut troupe_core::Registry) -> Result<()> {
    caps::register(registry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use troupe_core::{Paths, Settings, Store};

    fn ctx() -> Ctx {
        Ctx::new(
            Arc::new(Store::open_in_memory().unwrap()),
            Arc::new(Paths::rooted("C:/tmp/troupe-browser-test")),
            Arc::new(Settings::default()),
            troupe_core::Actor::human(troupe_core::Surface::Cli),
            troupe_core::Surface::Cli,
        )
    }

    #[test]
    fn browser_env_points_profile_and_temp_inside_the_troupe_home() {
        let env = browser_env(&ctx());
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        assert!(get("USERPROFILE").contains("troupe-browser-test"));
        assert!(get("TEMP").contains("troupe-browser-test"));
    }

    #[test]
    fn a_missing_binary_is_reported_as_unsupported() {
        let c = ctx();
        std::env::remove_var("AGENT_BROWSER_BIN");
        let r = run(&c, &["open", "example.com"]);
        assert!(matches!(r, Err(troupe_core::TroupeError::Unsupported(_))));
    }
}
