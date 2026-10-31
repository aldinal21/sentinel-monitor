$appDir = "$env:USERPROFILE\Apps\sentinel"
$exePath = "$appDir\sentinel.exe"

# 1. Startup Shortcut
$wsh = New-Object -ComObject WScript.Shell
$startupPath = [Environment]::GetFolderPath('Startup')
$shortcut = $wsh.CreateShortcut("$startupPath\SentinelMonitor.lnk")
$shortcut.TargetPath = $exePath
$shortcut.WorkingDirectory = $appDir
$shortcut.Save()
Write-Host "Sentinel startup shortcut created at $startupPath\SentinelMonitor.lnk"

# 2. Scheduled Task with HighestPrivileges (elevated for hardware temp)
$action = New-ScheduledTaskAction -Execute $exePath -WorkingDirectory $appDir
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)

Register-ScheduledTask -TaskName "SentinelMonitor" -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
Write-Host "Sentinel scheduled task registered (RunLevel: Highest)"
