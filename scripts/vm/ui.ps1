# usage: ui.ps1 <sortie.png> [x y [x y ...]] : clique aux points donnés (pixels écran), attend, puis capture l'écran.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public class Mouse {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
[Mouse]::SetProcessDPIAware() | Out-Null
$out = $args[0]
for ($i = 1; $i + 1 -lt $args.Count; $i += 2) { [Mouse]::Click([int]$args[$i], [int]$args[$i + 1]); Start-Sleep -Milliseconds 900 }
Start-Sleep -Milliseconds 700
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
"$($b.Width)x$($b.Height)" | Out-File C:\murmur-test\ui.txt
