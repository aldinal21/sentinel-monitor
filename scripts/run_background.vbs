Dim WshShell
Set WshShell = CreateObject("WScript.Shell")
WshShell.CurrentDirectory = "C:\Users\aldinal21\Projects\sentinel-monitor"
WshShell.Run """C:\Users\aldinal21\Projects\sentinel-monitor\target\release\sentinel-monitor.exe""", 0, False
