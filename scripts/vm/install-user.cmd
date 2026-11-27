@echo off
del C:\murmur-test\build.done 2>nul
taskkill /im murmur.exe /f /t >nul 2>&1
ping -n 4 127.0.0.1 >nul
"C:\m\src-tauri\target\release\bundle\nsis\murmur_0.10.2_arm64-setup.exe" /S
set CODE=%ERRORLEVEL%
start "" "%LOCALAPPDATA%\murmur\murmur.exe"
echo %CODE% > C:\murmur-test\build.done
