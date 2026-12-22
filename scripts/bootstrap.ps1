# troupe bootstrap for Windows: installs the local tools the built-ins need.
#
#   pwsh scripts/bootstrap.ps1
#
# It installs, under <repo>/.tools (never into your profile):
#   - agent-browser (npm) and Chrome for Testing (the browser agent)
#   - checks ffmpeg (needed by render.reel; install with `winget install Gyan.FFmpeg`)
# Then builds the workspace.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$tools = Join-Path $root '.tools'
$prefix = Join-Path $tools 'npm-global'
$cache = Join-Path $tools 'npm-cache'
$browserHome = Join-Path $tools 'agent-browser-home'
New-Item -ItemType Directory -Force $prefix, $cache, $browserHome | Out-Null

Write-Host '== agent-browser =='
$env:npm_config_cache = $cache
$abExe = Join-Path $prefix 'node_modules\agent-browser\bin\agent-browser-win32-x64.exe'
if (-not (Test-Path $abExe)) {
    npm install -g agent-browser --prefix $prefix --ignore-scripts
}
if (Test-Path $abExe) {
    & $abExe --version
    Write-Host '== Chrome for Testing =='
    # agent-browser installs Chrome under the user's home; point it at .tools instead.
    $old = $env:USERPROFILE
    try {
        $env:USERPROFILE = $browserHome
        $env:HOME = $browserHome
        & $abExe install
    } finally {
        $env:USERPROFILE = $old
    }
} else {
    Write-Warning "agent-browser did not install to $abExe"
}

Write-Host '== ffmpeg =='
$ffmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
if ($ffmpeg) { Write-Host "ffmpeg: $($ffmpeg.Source)" }
else { Write-Warning 'ffmpeg not found on PATH. Install it with: winget install Gyan.FFmpeg' }

Write-Host '== cargo build =='
if (Get-Command cargo -ErrorAction SilentlyContinue) {
    # Offline build uses the committed Cargo.lock and the local cargo cache; when
    # online `cargo update` re-resolves against crates.io if the lock looks stale.
    cargo build --workspace --offline
} else {
    Write-Warning 'Rust toolchain not found; install from https://rustup.rs'
}

Write-Host ''
Write-Host 'Ready. Next:'
Write-Host '  $env:OPENROUTER_API_KEY = "sk-or-..."'
Write-Host '  .\target\debug\troupe.exe doctor'
Write-Host '  .\target\debug\troupe.exe web      # browser studio'
Write-Host '  .\target\debug\troupe.exe-app      # desktop window'
