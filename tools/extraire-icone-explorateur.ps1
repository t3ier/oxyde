# Extrait l'icône de l'application « Explorateur de fichiers » (C:\Windows\explorer.exe) en un .ico multi-tailles (16 à 256 px).
# Reproductible : powershell -ExecutionPolicy Bypass -File tools\extraire-icone-explorateur.ps1 [-Sortie plugins\rust-explorer\app.ico] [-Index 0]
param([string]$Sortie = "$PSScriptRoot\..\plugins\rust-explorer\app.ico", [int]$Index = 0, [string]$Source = "$env:SystemRoot\explorer.exe")
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class PI {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern uint PrivateExtractIcons(string f, int i, int cx, int cy, IntPtr[] h, uint[] ids, uint n, uint fl);
  [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);
}
"@
$sizes = 16, 20, 24, 32, 40, 48, 64, 96, 128, 256
$png = @()
foreach ($s in $sizes) {
  $h = New-Object IntPtr[] 1; $ids = New-Object uint32[] 1
  if ([PI]::PrivateExtractIcons($Source, $Index, $s, $s, $h, $ids, 1, 0) -lt 1 -or $h[0] -eq [IntPtr]::Zero) { continue }
  $ico = [Drawing.Icon]::FromHandle($h[0])
  $bmp = New-Object Drawing.Bitmap $s, $s, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Transparent); $g.DrawIcon($ico, (New-Object Drawing.Rectangle 0, 0, $s, $s)); $g.Dispose()
  $ms = New-Object IO.MemoryStream; $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
  $png += ,@($s, $ms.ToArray()); $bmp.Dispose(); [PI]::DestroyIcon($h[0]) | Out-Null
}
if ($png.Count -eq 0) { throw "aucune icône extraite de $Source" }
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$png.Count)
$off = 6 + 16 * $png.Count
foreach ($p in $png) { $s = $p[0]; $b = $p[1]; $d = if ($s -ge 256) { 0 } else { $s }
  $w.Write([byte]$d); $w.Write([byte]$d); $w.Write([byte]0); $w.Write([byte]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$b.Length); $w.Write([uint32]$off); $off += $b.Length }
foreach ($p in $png) { $w.Write($p[1]) }
$w.Flush(); [IO.File]::WriteAllBytes([IO.Path]::GetFullPath($Sortie), $out.ToArray())
"$($png.Count) tailles -> $Sortie"
