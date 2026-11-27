@echo off
rem Essai de la piste « Autres » : son de la VM coupé, un fichier joué, capture en boucle 10 s, micro fermé.
del C:\murmur-test\build.done 2>nul
powershell -NoProfile -ExecutionPolicy Bypass -File C:\murmur-test\mute.ps1 on > C:\murmur-test\rec.log 2>&1
if errorlevel 1 (
  echo mute refuse >> C:\murmur-test\rec.log
  echo 9 > C:\murmur-test\build.done
  exit /b 9
)
start "" /b powershell -NoProfile -Command "$f = Get-ChildItem C:\murmur-test\lot2\autres\*.wav | Sort-Object Length -Descending | Select-Object -First 1; (New-Object Media.SoundPlayer $f.FullName).PlaySync()"
C:\m\src-tauri\target\release\murmur.exe --record-meeting 10 --skip-microphone --meeting-root C:\murmur-test\rec > C:\murmur-test\rec.json 2> C:\murmur-test\rec.err
set CODE=%ERRORLEVEL%
ping -n 3 127.0.0.1 >nul
taskkill /im powershell.exe /f >nul 2>&1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\murmur-test\mute.ps1 state >> C:\murmur-test\rec.log 2>&1
echo %CODE% > C:\murmur-test\build.done
