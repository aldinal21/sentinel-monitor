$WshShell = New-Object -ComObject WScript.Shell
$startupPath = [Environment]::GetFolderPath('Startup')
$shortcut = $WshShell.CreateShortcut("$startupPath\SentinelMonitor.lnk")
$shortcut.TargetPath = "wscript.exe"
$shortcut.Arguments = "`"C:\Users\aldinal21\Projects\sentinel-monitor\scripts\run_background.vbs`""
$shortcut.WorkingDirectory = "C:\Users\aldinal21\Projects\sentinel-monitor"
$shortcut.WindowStyle = 7
$shortcut.Save()
Write-Host "Sentinel startup shortcut created at $startupPath\SentinelMonitor.lnk"
