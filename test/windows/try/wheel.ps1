# wheel.ps1 X Y NOTCHES in|out: the pointer to a place on the screen and the wheel turned there, a notch at a time, as a hand does
param([int]$X, [int]$Y, [int]$Notches, [string]$Way)
Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, int d, System.UIntPtr e);'
[W.U]::SetProcessDPIAware() | Out-Null
[W.U]::SetCursorPos($X, $Y) | Out-Null; [W.U]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300
$step = 120; if ($Way -eq 'out') { $step = -120 }
for ($i = 0; $i -lt $Notches; $i++) { [W.U]::mouse_event(0x0800, 0, 0, $step, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
Write-Output "wheel $Way $Notches at $X,$Y"
