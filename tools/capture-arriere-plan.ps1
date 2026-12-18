# Lance une appli Oxyde SANS la mettre au premier plan, la capture (PrintWindow, hors écran : jamais de capture de l'écran réel), puis la ferme.
# Usage : capture-arriere-plan.ps1 -Exe <chemin> -Sortie <png> [-Arguments "page"] [-Theme dark|light]
param([string]$Exe, [string]$Sortie, [string]$Arguments = "", [string]$Theme = "dark", [int]$Flag = 2, [int]$MinLargeur = 200)
Add-Type -AssemblyName System.Drawing
Add-Type -Name Dpi -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[W.Dpi]::SetProcessDPIAware() | Out-Null
Add-Type @"
using System; using System.Runtime.InteropServices;
public class BG {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EW cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr h, IntPtr r, IntPtr rg, uint f);
  public delegate bool EW(IntPtr h, IntPtr l);
  public struct R { public int l, t, r, b; }
  public static int MIN = 200;
  public static IntPtr Find(uint pid) { IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); R r; if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r) && r.r - r.l > MIN) { found = h; return false; } return true; }, IntPtr.Zero);
    return found; }
}
"@
[BG]::MIN = $MinLargeur
$avant = [BG]::GetForegroundWindow()
$env:__COMPAT_LAYER = 'RunAsInvoker' # ignore requireAdministrator : pas d'invite UAC, et PrintWindow reste permis (même niveau d'intégrité)
$env:OXYDE_THEME = $Theme; $env:OXYDE_PREVIEW = '1' # PREVIEW : ignore le garde d'instance unique (la copie de l'utilisateur tourne déjà)
$p = if ($Arguments) { Start-Process $Exe -ArgumentList $Arguments -PassThru } else { Start-Process $Exe -PassThru }
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $h = [BG]::Find($p.Id) }
if ($h -ne [IntPtr]::Zero) {
  # au fond de la pile (HWND_BOTTOM, jamais visible derrière les autres fenêtres : DWM ne compose pas une fenêtre hors écran), sans activation ; on force le premier dessin puis PrintWindow (PW_RENDERFULLCONTENT).
  [BG]::ShowWindow($h, 4) | Out-Null # SW_SHOWNOACTIVATE
  [BG]::SetWindowPos($h, [IntPtr]1, 60, 60, 0, 0, 0x0011) | Out-Null
  Start-Sleep -Milliseconds 600
  [BG]::RedrawWindow($h, [IntPtr]::Zero, [IntPtr]::Zero, 0x0185) | Out-Null # INVALIDATE|ERASE|ALLCHILDREN|UPDATENOW
  Start-Sleep -Milliseconds 900
  $r = New-Object BG+R; [BG]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.r - $r.l), ($r.b - $r.t)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); $ok = [BG]::PrintWindow($h, $dc, $Flag); Write-Host "PrintWindow=$ok rect=$($r.l),$($r.t),$($r.r),$($r.b)"; $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save($Sortie)
}
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
if ($avant -ne [IntPtr]::Zero) { [BG]::SetForegroundWindow($avant) | Out-Null }
if ($h -eq [IntPtr]::Zero) { "aucune fenêtre trouvée" } else { "capture : $Sortie" }
