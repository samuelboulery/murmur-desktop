@echo off
rem Essai des chemins positifs de --platform-check, sans micro : texte sélectionné dans le Bloc-notes,
rem puis repli par le registre avec une entrée factice (retirée à la fin).
del C:\murmur-test\build.done 2>nul
set EXE=C:\m\src-tauri\target\release\murmur.exe
set K=HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\NonPackaged\C:#Windows#explorer.exe
echo Texte de test neutre pour la selection > C:\murmur-test\essai.txt
start "" notepad.exe C:\murmur-test\essai.txt
powershell -NoProfile -Command "Start-Sleep 3; $w = New-Object -ComObject WScript.Shell; $null = $w.AppActivate('essai'); Start-Sleep 1; $w.SendKeys('^a'); Start-Sleep 1"
"%EXE%" --platform-check > C:\murmur-test\essai-selection.json 2>nul
reg add "%K%" /v LastUsedTimeStart /t REG_QWORD /d 133000000000000000 /f >nul
reg add "%K%" /v LastUsedTimeStop /t REG_QWORD /d 0 /f >nul
"%EXE%" --platform-check > C:\murmur-test\essai-registre.json 2>nul
reg delete "%K%" /f >nul
taskkill /im notepad.exe /f >nul 2>&1
del C:\murmur-test\essai.txt
echo 0 > C:\murmur-test\build.done
