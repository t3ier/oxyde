# Builds the plugins and copies the exes listed in payload.txt into payload\. No admin needed.
#   powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1 [-Fast] [-Only rust-explorer,rust-search]
#   -Fast : profile "fast" (no LTO, parallel + incremental) into target\fast\ for dev iterations; omit it to ship.
#   -Only : (needs -Fast) cargo package names to rebuild, the others keep the exe already in payload\; omit it to rebuild everything.
param([switch]$Fast, [string[]]$Only = @())
$ErrorActionPreference = 'Stop'
if ($Only.Count -and -not $Fast) { throw '-Only is for dev iterations: use it with -Fast (a shipping build must rebuild every plugin in release)' }
$root = Split-Path $PSScriptRoot
$prof = if ($Fast) { 'fast' } else { 'release' }
# sccache (when installed) caches the dependencies across clean builds / branch switches.
if (-not $env:RUSTC_WRAPPER -and (Get-Command sccache -ErrorAction SilentlyContinue)) { $env:RUSTC_WRAPPER = 'sccache' }
function Build([string]$dir, [string[]]$a) {
    Push-Location $dir
    try { cargo build --profile $prof @a; if ($LASTEXITCODE) { throw "cargo build failed in $dir" } } finally { Pop-Location }
}
$all = $Only.Count -eq 0
$ws = @($Only | Where-Object { $_ -ne 'rust-search' })
if ($all) { Build $root '--workspace', '--exclude', 'oxyde' } # the launcher embeds payload\, so it is built after the copy
elseif ($ws.Count) { Build $root ($ws | ForEach-Object { '-p'; $_ }) }
if ($all -or $Only -contains 'rust-search') { Build "$root\plugins\rust-search" @() } # outside the workspace (needs panic = unwind, see Cargo.toml)
New-Item -ItemType Directory -Force "$root\payload" | Out-Null
foreach ($l in Get-Content "$root\payload.txt") {
    if ($l -match '^\s*(#|$)') { continue }
    $name, $src = $l -split '=', 2
    $src = $src.Trim() -replace '/release/', "/$prof/"
    $from = Join-Path $root $src
    if (-not $all -and -not (Test-Path $from)) { continue } # -Only: keep whatever payload\ already holds
    Copy-Item $from (Join-Path "$root\payload" $name.Trim()) -Force
}
Write-Host "payload\ refreshed ($prof)"
