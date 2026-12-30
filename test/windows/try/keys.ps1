# keys.ps1 VK: Ctrl and one key, by its Windows number, to the window in front
param([byte]$Key)
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.UIntPtr e);'
$none = [UIntPtr]::Zero
[W.K]::keybd_event(0x11, 0, 0, $none); [W.K]::keybd_event($Key, 0, 0, $none); Start-Sleep -Milliseconds 60
[W.K]::keybd_event($Key, 0, 2, $none); [W.K]::keybd_event(0x11, 0, 2, $none)
Write-Output "Ctrl and key $Key"
