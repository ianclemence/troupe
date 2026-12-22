# Scripts

## `bootstrap.ps1` — Windows setup

```powershell
pwsh scripts\bootstrap.ps1
```

It installs the local tools troupe's built-ins need, under `<repo>\.tools` and never into your
profile, then builds the workspace:

1. **`agent-browser`** (npm) into `.tools\npm-global`, with the npm cache in `.tools\npm-cache`.
   The npm package is installed without running its scripts; the binary the browser wrapper
   looks for is `.tools\npm-global\node_modules\agent-browser\bin\agent-browser-win32-x64.exe`.
2. **Chrome for Testing** with `agent-browser install`, run with `USERPROFILE` and `HOME`
   pointed at `.tools\agent-browser-home`.
3. **ffmpeg** is checked on `PATH` (needed by `render.reel`). It is not installed; the script
   names the command, `winget install Gyan.FFmpeg`.
4. **`cargo build --workspace --offline`** against the committed `Cargo.lock` and the local
   cargo cache. On a networked machine, `cargo update` re-resolves the lock if it looks stale.

When it finishes it prints the next steps:

```powershell
$env:OPENROUTER_API_KEY = "sk-or-..."
.\target\debug\troupe.exe doctor
.\target\debug\troupe.exe web        # browser studio
.\target\debug\troupe.exe-app        # desktop window
```

Requirements: PowerShell 7 (`pwsh`), npm, and a Rust toolchain (rustup.rs). Run it from
anywhere — it works from its own location (`$PSScriptRoot`) and changes the build directory
to the repository root.

To undo: delete `.tools` (the npm install, the browser download and the build caches are all
there) and `target`.

On Unix there is no equivalent script: `cargo build --release`, and
`npm install -g agent-browser && agent-browser install` if you want the browser agent.
