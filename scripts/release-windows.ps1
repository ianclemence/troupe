# Builds and packages the Windows app for troupe.
#
# Builds the release binaries (troupe + troupe-app), then writes to dist/:
#   troupe-<version>-windows-x64-setup.exe   per-user NSIS installer
#   troupe-<version>-windows-x64.zip         portable zip (troupe.exe + troupe-app.exe)
#
# Usage:
#   .\scripts\release-windows.ps1            (runs the test suite first)
#   .\scripts\release-windows.ps1 -SkipTests
#
# Requires cargo on PATH and NSIS (makensis). NSIS is looked up on PATH and in
# the usual places (C:\tools\nsis\*\makensis.exe, Program Files\NSIS).

[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$SkipBuild,
    [string]$Msi = ""
)

$ErrorActionPreference = "Continue"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw "could not read the version from Cargo.toml" }

Write-Host "==> troupe $version for windows x64" -ForegroundColor Cyan

if (-not $SkipTests) {
    Write-Host "==> cargo test --workspace --offline" -ForegroundColor Cyan
    $env:CARGO_NET_OFFLINE = "true"
    cargo test --workspace --offline
    if ($LASTEXITCODE -ne 0) { throw "the test suite failed" }
}

if (-not $SkipBuild) {
    Write-Host "==> cargo build --release -p troupe-cli -p troupe-app" -ForegroundColor Cyan
    $env:CARGO_NET_OFFLINE = "true"
    cargo build --release -p troupe-cli -p troupe-app --offline
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

foreach ($f in @("target\release\troupe.exe", "target\release\troupe-app.exe")) {
    if (-not (Test-Path $f)) { throw "missing ${f}: build first" }
}

$out = & .\target\release\troupe.exe --version
Write-Host "built: $out"
if ("$out" -notmatch [regex]::Escape($version)) { throw "the built binary reports an unexpected version: $out" }

$makensis = $null
if ($Msi) {
    $makensis = $Msi
} else {
    $c = Get-Command makensis -ErrorAction SilentlyContinue
    if ($c) { $makensis = $c.Source }
}
if (-not $makensis) {
    $cands = @()
    $cands += Get-ChildItem "C:\tools\nsis" -Recurse -Filter "makensis.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    $cands += Get-ChildItem "C:\Program Files (x86)\NSIS\makensis.exe", "C:\Program Files\NSIS\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    $m = $cands | Where-Object { $_ } | Select-Object -First 1
    if ($m) { $makensis = $m.FullName }
}
if (-not $makensis -or -not (Test-Path $makensis)) {
    Write-Host "WARNING: NSIS (makensis) was not found; skipping the installer, writing the portable zip only." -ForegroundColor Yellow
    Write-Host "         Install NSIS or pass -Msi <path to makensis.exe>." -ForegroundColor Yellow
}

New-Item -ItemType Directory -Force dist | Out-Null

$setup = Join-Path $PWD "dist\troupe-$version-windows-x64-setup.exe"
if ($makensis) {
    Write-Host "==> makensis $makensis" -ForegroundColor Cyan
    & $makensis "/DVERSION=$version" "/DSOURCE=$PWD\target\release\troupe.exe" "/DDESKTOP=$PWD\target\release\troupe-app.exe" "/DOUTFILE=$setup" "/DROOT=$PWD" "installer\troupe-app.nsi"
    if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
    if (-not (Test-Path $setup)) { throw "the installer was not written" }
}

$stage = "dist\zip\troupe-$version-windows-x64"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item target\release\troupe.exe, target\release\troupe-app.exe, LICENSE, README.md -Destination $stage -Force
$zip = Join-Path $PWD "dist\troupe-$version-windows-x64.zip"
Compress-Archive -Path "$stage\*" -DestinationPath $zip -Force
Write-Host "wrote dist\troupe-$version-windows-x64.zip" -ForegroundColor Green
if ($makensis) { Write-Host "wrote dist\troupe-$version-windows-x64-setup.exe" -ForegroundColor Green }
