@echo off
rem Essai des voix : modèles de voix posés dans le dossier de l'app, puis --process-meeting sur un dialogue à deux voix.
del C:\klythi-test\build.done 2>nul
taskkill /im klythi.exe /f /t >nul 2>&1
ping -n 3 127.0.0.1 >nul
if not exist "%APPDATA%\app.klythi.desktop\modeles" mkdir "%APPDATA%\app.klythi.desktop\modeles"
copy /y C:\klythi-test\voix\model.onnx "%APPDATA%\app.klythi.desktop\modeles\" >nul
copy /y C:\klythi-test\voix\3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx "%APPDATA%\app.klythi.desktop\modeles\" >nul
if not exist C:\klythi-test\reunion2\autres mkdir C:\klythi-test\reunion2\autres
if not exist C:\klythi-test\reunion2\moi mkdir C:\klythi-test\reunion2\moi
copy /y C:\klythi-test\voix\dialogue.wav C:\klythi-test\reunion2\autres\essai.wav >nul
copy /y C:\klythi-test\reunion\moi\essai.wav C:\klythi-test\reunion2\moi\essai.wav >nul
"%LOCALAPPDATA%\klythi\klythi.exe" --process-meeting C:\klythi-test\reunion2 > C:\klythi-test\proc.json 2> C:\klythi-test\build.log
echo %ERRORLEVEL% > C:\klythi-test\build.done
