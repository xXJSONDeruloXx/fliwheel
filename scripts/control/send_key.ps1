# send_key.ps1 -Title "44444 [eapp]" -Key Enter|M|Up|Down|Left|Right -HoldMs 120
# send_key.ps1 -Title "44444 [eapp]" -Wheel 3        (mouse wheel clicks over the window; negative = back)
#
# Delivers genuine keyboard / mouse-wheel input to a headed `eapp` window. minifb on Windows maps keys by
# hardware SCANCODE, so a bare virtual-key `keybd_event` (scancode 0) is ignored: this passes both.
# The window is brought to the foreground first (a background process cannot receive the keystroke).
param(
  [string]$Title = "eapp",
  [string]$Key = "",
  [int]$HoldMs = 120,
  [int]$Wheel = 0
)
Add-Type @"
using System; using System.Runtime.InteropServices;
public class FwInput {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool f);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, int data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static void Focus(IntPtr h) {
    uint p; uint fg = GetWindowThreadProcessId(GetForegroundWindow(), out p); uint me = GetCurrentThreadId();
    AttachThreadInput(me, fg, true); ShowWindow(h, 9); SetForegroundWindow(h); AttachThreadInput(me, fg, false);
  }
}
"@
$p = Get-Process | Where-Object { $_.MainWindowTitle.Contains($Title) } | Select-Object -First 1
if (-not $p) { Write-Error "no window titled like '$Title'"; exit 1 }
[FwInput]::Focus($p.MainWindowHandle)
Start-Sleep -Milliseconds 400
# (virtual key, scancode, extended flag): Action is Enter, Menu is M, directions are the arrows.
$keys = @{
  'Enter' = @(0x0D, 0x1C, 0); 'M' = @(0x4D, 0x32, 0)
  'Up' = @(0x26, 0x48, 1); 'Down' = @(0x28, 0x50, 1); 'Left' = @(0x25, 0x4B, 1); 'Right' = @(0x27, 0x4D, 1)
}
if ($Key) {
  $k = $keys[$Key]; if (-not $k) { Write-Error "unknown key $Key"; exit 1 }
  $ext = if ($k[2]) { 1 } else { 0 }
  [FwInput]::keybd_event([byte]$k[0], [byte]$k[1], $ext, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds $HoldMs
  [FwInput]::keybd_event([byte]$k[0], [byte]$k[1], (2 -bor $ext), [UIntPtr]::Zero)
}
if ($Wheel -ne 0) {
  $r = New-Object FwInput+RECT; [FwInput]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
  [FwInput]::SetCursorPos([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2)) | Out-Null
  $n = [Math]::Abs($Wheel); $dir = [Math]::Sign($Wheel)
  for ($i = 0; $i -lt $n; $i++) { [FwInput]::mouse_event(0x0800, 0, 0, $dir * 120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }
}
