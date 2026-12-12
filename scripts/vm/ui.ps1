# usage: ui.ps1 <sortie.png> [x y | k=<touches SendKeys> | w=<molette, négatif vers le bas>]... : clique aux points donnés (pixels écran) ou tape les touches, attend, puis capture l'écran.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public class Mouse {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  public static void Wheel(int d) { mouse_event(0x0800, 0, 0, unchecked((uint)d), UIntPtr.Zero); }
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
[Mouse]::SetProcessDPIAware() | Out-Null
$out = $args[0]
$i = 1
while ($i -lt $args.Count) {
  $a = [string]$args[$i]
  if ($a.StartsWith("w=")) { [Mouse]::Wheel([int]$a.Substring(2)); $i += 1 }
  elseif ($a.StartsWith("k=")) { [System.Windows.Forms.SendKeys]::SendWait($a.Substring(2)); $i += 1 }
  else { [Mouse]::Click([int]$args[$i], [int]$args[$i + 1]); $i += 2 }
  Start-Sleep -Milliseconds 900
}
Start-Sleep -Milliseconds 700
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
"$($b.Width)x$($b.Height)" | Out-File C:\klythi-test\ui.txt
