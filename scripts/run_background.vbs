Dim WshShell
Set WshShell = CreateObject("WScript.Shell")
WshShell.CurrentDirectory = "C:\Users\aldinal21\Projects\sentinel-monitor"
WshShell.Run "cmd /c ""C:\Users\aldinal21\AppData\Local\Microsoft\WinGet\Packages\astral-sh.uv_Microsoft.Winget.Source_8wekyb3d8bbwe\uv.exe"" run --with psutil python src\status_board.py", 0, False
WshShell.Run "cmd /c ""C:\Users\aldinal21\.local\bin\glances.exe"" -s -C ""C:\Users\aldinal21\Projects\sentinel-monitor\config\glances.conf""", 0, False
