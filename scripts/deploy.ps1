# Deploy to ~/Apps/sentinel on Windows
$appDir = "$env:USERPROFILE\Apps\sentinel"
if (!(Test-Path $appDir)) {
    New-Item -ItemType Directory -Path $appDir | Out-Null
}

# Stop running instance if any
Get-Process -Name "sentinel" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

# Copy binary & config
if (Test-Path "sentinel.exe") {
    Copy-Item "sentinel.exe" -Destination "$appDir\sentinel.exe" -Force
}
if (!(Test-Path "$appDir\.env") -and (Test-Path ".env")) {
    Copy-Item ".env" -Destination "$appDir\.env"
}

# Restart daemon via scheduled task or background process
$task = Get-ScheduledTask -TaskName "SentinelMonitor" -ErrorAction SilentlyContinue
if ($task) {
    Start-ScheduledTask -TaskName "SentinelMonitor"
} else {
    Start-Process -FilePath "$appDir\sentinel.exe" -WorkingDirectory $appDir
}
Write-Host "Deployed & restarted sentinel at $appDir"
