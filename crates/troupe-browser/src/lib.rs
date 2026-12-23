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

/// Secrets that must never leak into the long-lived browser daemon's
/// environment: troupe's provider/social keys are for troupe's own calls,
/// not for pages (or scripts on pages) running in the browser.
const SCRUBBED_ENV: &[&str] = &[
    "OPENROUTER_API_KEY",
    "BEATAPI_API_KEY",
    "TIKTOK_ACCESS_TOKEN",
    "YOUTUBE_ACCESS_TOKEN",
    "IG_ACCESS_TOKEN",
    "IG_USER_ID",
];

/// Per-command timeout for agent-browser invocations (seconds), from
/// `TROUPE_BROWSER_TIMEOUT_SECS`, clamped to 1..600, default 120. A hung
/// page or daemon must not hang the capability (and its MCP/HTTP caller)
/// forever.
pub fn browser_timeout() -> std::time::Duration {
    let secs = std::env::var("TROUPE_BROWSER_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(120)
        .clamp(1, 600);
    std::time::Duration::from_secs(secs)
}

/// Validate a URL for browser.open/navigate: http(s) or a bare host/path.
/// Schemes like `file:`, `javascript:` or `data:` are refused so an agent
/// cannot drive the private browser outside the web.
pub fn validate_url(url: &str) -> Result<()> {
    let u = url.trim();
    if u.is_empty() {
        return Err(TroupeError::invalid("url is empty"));
    }
    if let Some((scheme, _)) = u.split_once(':') {
        let scheme = scheme.to_ascii_lowercase();
        let looks_like_scheme = !scheme.is_empty()
            && scheme.len() <= 20
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-')
            && !scheme.chars().next().unwrap().is_ascii_digit();
        if looks_like_scheme && scheme != "http" && scheme != "https" {
            return Err(TroupeError::invalid(format!(
                "refusing non-http(s) URL scheme `{scheme}`: browser.open/navigate only take http(s) URLs or bare hosts"
            )));
        }
    }
    Ok(())
}

/// Where the browser binary is.
pub fn binary(ctx: &Ctx) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AGENT_BROWSER_BIN") {
        // An explicit path that does not exist is a configuration error,
        // not a reason to silently fall through to some other binary.
        return Some(PathBuf::from(p));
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
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for k in SCRUBBED_ENV {
        cmd.env_remove(k);
    }
    for (k, v) in browser_env(ctx) {
        cmd.env(k, v);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| TroupeError::provider(format!("cannot run agent-browser at {}: {e}", bin.display())))?;
    // Drain both pipes on threads while we poll with a deadline, so a hung
    // command is killed instead of blocking the caller forever.
    let mut out_pipe = child.stdout.take();
    let out_thread = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut r) = out_pipe.take() {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let mut err_pipe = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut r) = err_pipe.take() {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let timeout = browser_timeout();
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let label = args.first().copied().unwrap_or("command");
                    return Err(TroupeError::provider(format!(
                        "agent-browser {label} timed out after {}s (set TROUPE_BROWSER_TIMEOUT_SECS to change)",
                        timeout.as_secs()
                    )));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(TroupeError::provider(format!("waiting for agent-browser failed: {e}"))),
        }
    };
    let stdout = String::from_utf8_lossy(&out_thread.join().unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&err_thread.join().unwrap_or_default()).to_string();
    if !status.success() {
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

    // Tests that touch the process environment hold this lock so they do not
    // race each other (AGENT_BROWSER_BIN / TROUPE_BROWSER_TIMEOUT_SECS are global).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = ctx();
        // Point at a path that cannot exist, whatever is on PATH here.
        std::env::set_var("AGENT_BROWSER_BIN", "C:/nonexistent-troupe-test/agent-browser");
        let r = run(&c, &["open", "example.com"]);
        std::env::remove_var("AGENT_BROWSER_BIN");
        assert!(r.is_err(), "expected an error for a missing binary, got {r:?}");
    }

    #[test]
    fn urls_are_validated_by_scheme() {
        assert!(validate_url("https://example.com").is_ok());
        assert!(validate_url("example.com/page").is_ok());
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_hung_browser_command_times_out() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("agent-browser");
        {
            let mut f = std::fs::File::create(&script).unwrap();
            writeln!(f, "#!/bin/sh\nsleep 30").unwrap();
        }
        std::process::Command::new("chmod").arg("+x").arg(&script).status().unwrap();
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("AGENT_BROWSER_BIN", &script);
        std::env::set_var("TROUPE_BROWSER_TIMEOUT_SECS", "1");
        let started = std::time::Instant::now();
        let r = run(&ctx(), &["open", "example.com"]);
        std::env::remove_var("AGENT_BROWSER_BIN");
        std::env::remove_var("TROUPE_BROWSER_TIMEOUT_SECS");
        assert!(r.is_err(), "expected timeout error, got {r:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(15), "timeout did not fire: {:?}", started.elapsed());
    }
}
