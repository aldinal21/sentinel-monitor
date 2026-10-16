$WshShell = New-Object -ComObject WScript.Shell
$startupPath = [Environment]::GetFolderPath('Startup')
$appDir = "$env:USERPROFILE\Apps\sentinel-monitor"
$shortcut = $WshShell.CreateShortcut("$startupPath\SentinelMonitor.lnk")
$shortcut.TargetPath = "wscript.exe"
$shortcut.Arguments = "`"$appDir\run_background.vbs`""
$shortcut.WorkingDirectory = $appDir
$shortcut.WindowStyle = 7
$shortcut.Save()
Write-Host "Sentinel startup shortcut created at $startupPath\SentinelMonitor.lnk"
