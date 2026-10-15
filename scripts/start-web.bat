@echo off
title Sentinel Glances Web Monitor
echo Starting Sentinel Glances Web Server at http://localhost:61208 ...
"%USERPROFILE%\.local\bin\glances.exe" -w -C "C:\Users\aldinal21\Projects\sentinel-monitor\config\glances.conf"
pause
