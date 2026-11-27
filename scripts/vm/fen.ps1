# usage: fen.ps1 [x y]... : clique aux points, puis note pendant 3 s les fenêtres de murmur.exe (titre, classe, cadre, visible) et la fenêtre au premier plan.
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public class Fen {
  public delegate bool Cb(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public static string Desc(IntPtr h) { var t = new StringBuilder(200); var c = new StringBuilder(200); GetWindowText(h, t, 200); GetClassName(h, c, 200); R r; GetWindowRect(h, out r); uint pid; GetWindowThreadProcessId(h, out pid); return String.Format("pid={0} [{1}] ({2}) {3},{4} {5}x{6} vis={7}", pid, t, c, r.l, r.t, r.r - r.l, r.b - r.t, IsWindowVisible(h)); }
  public static List<string> Liste(HashSet<uint> pids) { var o = new List<string>(); EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); R r; GetWindowRect(h, out r); if (pids.Contains(pid) && (r.r - r.l) > 50) o.Add(Desc(h)); return true; }, IntPtr.Zero); return o; }
}
'@
[Fen]::SetProcessDPIAware() | Out-Null
$pids = New-Object 'System.Collections.Generic.HashSet[uint32]'
Get-Process murmur -ErrorAction SilentlyContinue | ForEach-Object { [void]$pids.Add([uint32]$_.Id) }
$out = @("avant:") + [Fen]::Liste($pids)
$i = 0
while ($i -lt $args.Count) { [Fen]::Click([int]$args[$i], [int]$args[$i + 1]); $i += 2; if ($i -lt $args.Count) { Start-Sleep -Milliseconds 900 } }
foreach ($n in 1..15) {
  Start-Sleep -Milliseconds 200
  $out += "t=$($n * 200) premier plan: " + [Fen]::Desc([Fen]::GetForegroundWindow())
  $out += [Fen]::Liste($pids) | Where-Object { $_ -match '308|434|panneau|Panneau' -or $_ -match 'vis=True' }
}
$out | Out-File -Encoding utf8 C:\murmur-test\fen.txt
