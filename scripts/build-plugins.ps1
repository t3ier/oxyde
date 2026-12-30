# Builds the plugins and copies the exes listed in payload.txt into payload\. No admin needed.
#   powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1 [-Fast] [-Only debloat,cleanup]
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
if ($all) { Build $root '--workspace', '--exclude', 'oxyde' } # the launcher embeds payload\, so it is built after the copy
else { Build $root ($Only | ForEach-Object { '-p'; $_ }) }
# Les applications à interface web ont leur propre espace de travail (apps\) : toujours en release.
foreach ($app in @{ exe = 'documents-techniques'; dossier = 'documents' }, @{ exe = 'diagrammes'; dossier = 'diagrammes' }) {
    if (-not ($all -or $Only -contains $app.exe)) { continue }
    Push-Location "$root\apps\$($app.dossier)"
    try {
        if (-not (Test-Path node_modules)) { npm ci --no-audit --no-fund; if ($LASTEXITCODE) { throw 'npm ci failed' } }
        npm run build; if ($LASTEXITCODE) { throw 'npm run build failed' }
        cargo build --release -p $app.exe; if ($LASTEXITCODE) { throw 'cargo build failed in apps' }
    } finally { Pop-Location }
}
New-Item -ItemType Directory -Force "$root\payload" | Out-Null
foreach ($l in Get-Content "$root\payload.txt") {
    if ($l -match '^\s*(#|$)') { continue }
    $name, $src = $l -split '=', 2
    $src = $src.Trim()
    if ($src -notlike 'apps/*') { $src = $src -replace '/release/', "/$prof/" }
    $from = Join-Path $root $src
    if (-not $all -and -not (Test-Path $from)) { continue } # -Only: keep whatever payload\ already holds
    Copy-Item $from (Join-Path "$root\payload" $name.Trim()) -Force
}
Write-Host "payload\ refreshed ($prof)"
