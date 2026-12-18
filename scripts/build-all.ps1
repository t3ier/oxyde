# Full build: the plugins into payload\, then the launcher with all of them embedded (one self-contained exe).
#   powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1 [-Fast] [-Only rust-explorer]
#   -Fast : dev profile (no LTO, incremental) -> target\fast\oxyde.exe; omit it for the shipping build -> target\release\oxyde.exe
#   -Only : (needs -Fast) rebuild just these cargo packages (e.g. rust-explorer), the rest of payload\ is reused
# Close a running oxyde.exe first.
param([switch]$Fast, [string[]]$Only = @())
$ErrorActionPreference = 'Stop'
if ($Only.Count -and -not $Fast) { throw '-Only is for dev iterations: use it with -Fast (a shipping build must rebuild every plugin in release)' }
$root = Split-Path $PSScriptRoot
$prof = if ($Fast) { 'fast' } else { 'release' }
& "$PSScriptRoot\build-plugins.ps1" -Fast:$Fast -Only $Only
if (-not $env:RUSTC_WRAPPER -and (Get-Command sccache -ErrorAction SilentlyContinue)) { $env:RUSTC_WRAPPER = 'sccache' }
Push-Location $root
try { cargo build --profile $prof -p oxyde; if ($LASTEXITCODE) { throw 'launcher build failed' } } finally { Pop-Location }
Write-Host "done: $root\target\$prof\oxyde.exe"
