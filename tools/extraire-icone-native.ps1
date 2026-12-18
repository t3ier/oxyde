# Extrait l'icône NATIVE d'une application Windows telle que le shell la dessine dans la barre des tâches (logo du paquet pour une
# application du Store, icône de l'exécutable sinon) en un .ico multi-tailles (16 à 256 px, PNG 32 bits avec alpha).
#   powershell -ExecutionPolicy Bypass -File tools\extraire-icone-native.ps1 -Source 'shell:AppsFolder\Microsoft.Windows.Explorer' -Sortie plugins\rust-explorer\app.ico
# Sources : shell:AppsFolder\<AUMID> (applications du Store, Paramètres, Photos, Explorateur) ou un chemin d'exécutable (Taskmgr.exe).
param([Parameter(Mandatory)][string]$Source, [Parameter(Mandatory)][string]$Sortie)
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Runtime.InteropServices; using System.Drawing; using System.Drawing.Imaging;
[ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IImgFactory { [PreserveSig] int GetImage(long size, int flags, out IntPtr bmp); }
public static class NativeIcon {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHCreateItemFromParsingName(string p, IntPtr b, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object o);
  [DllImport("gdi32.dll")] static extern int GetObject(IntPtr h, int n, IntPtr o);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct BM { public int type, w, h, stride; public short planes, bits; public IntPtr data; }
  public static byte[] Png(string path, int px) {
    Guid g = new Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"); object o;
    if (SHCreateItemFromParsingName(path, IntPtr.Zero, ref g, out o) != 0) return null;
    IntPtr h; long sz = ((long)px << 32) | (uint)px;
    if (((IImgFactory)o).GetImage(sz, 0x4, out h) != 0 || h == IntPtr.Zero) return null; // SIIGBF_ICONONLY
    IntPtr buf = Marshal.AllocHGlobal(64); GetObject(h, 32, buf);
    BM bm = (BM)Marshal.PtrToStructure(buf, typeof(BM)); Marshal.FreeHGlobal(buf);
    Bitmap pa = new Bitmap(bm.w, Math.Abs(bm.h), bm.stride, PixelFormat.Format32bppPArgb, bm.data);
    Bitmap outb = new Bitmap(bm.w, Math.Abs(bm.h), PixelFormat.Format32bppArgb);
    using (Graphics gr = Graphics.FromImage(outb)) { gr.Clear(Color.Transparent); gr.DrawImage(pa, 0, 0, bm.w, Math.Abs(bm.h)); }
    if (bm.h > 0) outb.RotateFlip(RotateFlipType.RotateNoneFlipY); // bottom-up DIB
    var ms = new System.IO.MemoryStream(); outb.Save(ms, ImageFormat.Png); pa.Dispose(); outb.Dispose(); DeleteObject(h);
    return ms.ToArray();
  }
}
'@
$png = @()
foreach ($s in 16, 20, 24, 32, 40, 48, 64, 96, 128, 256) { $b = [NativeIcon]::Png($Source, $s); if ($b) { $png += ,@($s, $b) } }
if ($png.Count -eq 0) { throw "aucune icône pour $Source" }
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$png.Count)
$off = 6 + 16 * $png.Count
foreach ($p in $png) { $s = $p[0]; $b = $p[1]; $d = if ($s -ge 256) { 0 } else { $s }
  $w.Write([byte]$d); $w.Write([byte]$d); $w.Write([byte]0); $w.Write([byte]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$b.Length); $w.Write([uint32]$off); $off += $b.Length }
foreach ($p in $png) { $w.Write($p[1]) }
$w.Flush(); [IO.File]::WriteAllBytes([IO.Path]::GetFullPath($Sortie), $out.ToArray())
"$($png.Count) tailles -> $Sortie"
