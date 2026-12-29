# mouse.ps1 X Y [DX DY]: a click there, or the left button held and moved by DX DY, as a hand does
param([int]$X, [int]$Y, [int]$DX = 0, [int]$DY = 0)
Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, int d, System.UIntPtr e);'
[W.U]::SetProcessDPIAware() | Out-Null
$none = [UIntPtr]::Zero
[W.U]::SetCursorPos($X, $Y) | Out-Null; [W.U]::mouse_event(1, 1, 0, 0, $none); Start-Sleep -Milliseconds 300
[W.U]::mouse_event(2, 0, 0, 0, $none); Start-Sleep -Milliseconds 60
if ($DX -or $DY) { for ($i = 1; $i -le 20; $i++) { [W.U]::SetCursorPos($X + $DX * $i / 20, $Y + $DY * $i / 20) | Out-Null; [W.U]::mouse_event(1, 0, 0, 0, $none); Start-Sleep -Milliseconds 30 } }
[W.U]::mouse_event(4, 0, 0, 0, $none)
Write-Output "mouse at $X,$Y moved $DX,$DY"
