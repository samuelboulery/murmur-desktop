@echo off
del C:\klythi-test\build.done 2>nul
taskkill /im klythi.exe /f /t >nul 2>&1
ping -n 4 127.0.0.1 >nul
"C:\m\src-tauri\target\release\bundle\nsis\klythi_0.10.2_arm64-setup.exe" /S
set CODE=%ERRORLEVEL%
start "" "%LOCALAPPDATA%\klythi\klythi.exe"
echo %CODE% > C:\klythi-test\build.done
