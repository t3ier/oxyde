# Lance un programme Oxyde en mode aperçu, attend qu'il ouvre un menu contextuel (classe #32768) et le capture (PrintWindow, hors écran).
# Usage : capture-menu.ps1 -Exe <chemin> -Sortie <png> [-Arguments "--page processus"] [-Theme dark|light] [-Delai 5]
param([string]$Exe, [string]$Sortie, [string]$Arguments = "", [string]$Theme = "dark", [int]$Delai = 5, [string]$Menu = "1")
Add-Type -AssemblyName System.Drawing
Add-Type -Name Dpi -Namespace W2 -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[W2.Dpi]::SetProcessDPIAware() | Out-Null
Add-Type -Name Fg -Namespace W2 -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);'
$avant = [W2.Fg]::GetForegroundWindow()
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class MN {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EW cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public delegate bool EW(IntPtr h, IntPtr l);
  public struct R { public int l, t, r, b; }
  public static IntPtr Find(uint pid) { IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var sb = new StringBuilder(32); GetClassName(h, sb, 32);
      if (p == pid && IsWindowVisible(h) && (sb.ToString() == "#32768" || sb.ToString() == "OxydeCMenu")) { found = h; return false; } return true; }, IntPtr.Zero);
    return found; }
}
"@
$env:__COMPAT_LAYER = 'RunAsInvoker'
$env:OXYDE_THEME = $Theme; $env:OXYDE_PREVIEW = '1'; $env:OXYDE_PREVIEW_MENU = $Menu
$p = if ($Arguments) { Start-Process $Exe -ArgumentList $Arguments -PassThru } else { Start-Process $Exe -PassThru }
$h = [IntPtr]::Zero
for ($i = 0; $i -lt ($Delai * 4 + 20) -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $h = [MN]::Find($p.Id) }
if ($h -ne [IntPtr]::Zero) {
  Start-Sleep -Milliseconds 400
  $r = New-Object MN+R; [MN]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.r - $r.l), ($r.b - $r.t)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); $ok = [MN]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save($Sortie); "capture : $Sortie ($ok) $($r.l),$($r.t),$($r.r),$($r.b)"
} else { "aucun menu trouvé" }
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
if ($avant -ne [IntPtr]::Zero) { [W2.Fg]::SetForegroundWindow($avant) | Out-Null }
