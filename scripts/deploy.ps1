# Stop running instance if any
Get-Process -Name "sentinel-monitor" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

# Build release
cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Error "Build failed!"
    exit 1
}

# Deploy to ~/Apps/sentinel-monitor
$appDir = "$env:USERPROFILE\Apps\sentinel-monitor"
if (!(Test-Path $appDir)) {
    New-Item -ItemType Directory -Path $appDir | Out-Null
}

Copy-Item "target\release\sentinel-monitor.exe" -Destination "$appDir\sentinel-monitor.exe" -Force
if (!(Test-Path "$appDir\.env")) {
    Copy-Item ".env" -Destination "$appDir\.env"
}
if (!(Test-Path "$appDir\run_background.vbs")) {
    Copy-Item "scripts\run_background.vbs" -Destination "$appDir\run_background.vbs"
}

# Restart daemon in background
Start-Process "wscript.exe" -ArgumentList "`"$appDir\run_background.vbs`""
Write-Host "Deployed & restarted sentinel-monitor at $appDir"
