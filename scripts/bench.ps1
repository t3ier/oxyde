# Run from an ADMIN PowerShell: powershell -ExecutionPolicy Bypass -File scripts\bench.ps1
# Compares our Task manager.exe with Taskmgr.exe. Changes nothing on the system.
$root = Split-Path $PSScriptRoot
$tm = Join-Path $root 'payload\Task manager.exe'
function Mem($exe, $name) {
    $p = Start-Process $exe -PassThru; Start-Sleep 5; $p.Refresh()
    $o = "{0}: WS {1} MB, private {2} MB, CPU {3:N1}s" -f $name, [math]::Round($p.WorkingSet64/1MB,1), [math]::Round($p.PrivateMemorySize64/1MB,1), $p.TotalProcessorTime.TotalSeconds
    Stop-Process $p -Force; $o
}
"== Task manager =="
Mem $tm 'ours'
Mem 'C:\Windows\System32\Taskmgr.exe' 'Windows Taskmgr'
