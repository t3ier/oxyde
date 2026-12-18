# Vérifie la charte (docs/CHARTE.md) après chaque ajout ou modification : tests de charte (src/charte.rs) + compilation sans avertissement.
# Usage : powershell -NoProfile -ExecutionPolicy Bypass -File tools\verifier-charte.ps1
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:__COMPAT_LAYER = 'RunAsInvoker' # l'exe de test porte le manifeste administrateur : sans cela il ne démarre pas depuis un shell normal
$t = cmd /c "cargo test -p oxyde --bin oxyde charte:: 2>&1"
$ok = $LASTEXITCODE -eq 0
$t | Select-String ':\d+: |test result|panicked|^error' | Select-Object -First 40
if (-not $ok) { Write-Host 'CHARTE : ECHEC (tests de charte)'; exit 1 }
$b = cmd /c "cargo build --profile fast --workspace 2>&1"
if ($LASTEXITCODE -ne 0) { $b | Select-String '^error' -Context 0,5 | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (compilation)'; exit 1 }
$w = $b | Select-String '^warning'
if ($w) { $w | Select-Object -First 20; Write-Host 'CHARTE : avertissements de compilation (code mort ?)'; exit 1 }
# Qualité : clippy (correctness / suspicious / perf bloquants) sur le workspace et sur rust-search (hors workspace), puis tous les tests.
$c = cmd /c "cargo clippy --workspace --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::perf 2>&1"
if ($LASTEXITCODE -ne 0) { $c | Select-String '^error' -Context 0,6 | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (clippy)'; exit 1 }
$c = cmd /c "cargo clippy --manifest-path plugins\rust-search\Cargo.toml --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::perf 2>&1"
if ($LASTEXITCODE -ne 0) { $c | Select-String '^error' -Context 0,6 | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (clippy rust-search)'; exit 1 }
$t = cmd /c "cargo test --workspace 2>&1"
if ($LASTEXITCODE -ne 0) { $t | Select-String 'FAILED|panicked|^error' | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (tests du workspace)'; exit 1 }
$t = cmd /c "cargo test -p oxyde --bin oxyde 2>&1"
if ($LASTEXITCODE -ne 0) { $t | Select-String 'FAILED|panicked|^error' | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (tests de l''application)'; exit 1 }
$t = cmd /c "cargo test --manifest-path plugins\rust-search\Cargo.toml 2>&1"
if ($LASTEXITCODE -ne 0) { $t | Select-String 'FAILED|panicked|^error' | Select-Object -First 20; Write-Host 'CHARTE : ECHEC (tests rust-search)'; exit 1 }
Write-Host 'CHARTE : OK'
