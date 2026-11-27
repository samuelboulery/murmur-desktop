@echo off
rem Essai des voix : modèles de voix posés dans le dossier de l'app, puis --process-meeting sur un dialogue à deux voix.
del C:\murmur-test\build.done 2>nul
taskkill /im murmur.exe /f /t >nul 2>&1
ping -n 3 127.0.0.1 >nul
if not exist "%APPDATA%\fr.murmur.desktop\modeles" mkdir "%APPDATA%\fr.murmur.desktop\modeles"
copy /y C:\murmur-test\voix\model.onnx "%APPDATA%\fr.murmur.desktop\modeles\" >nul
copy /y C:\murmur-test\voix\3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx "%APPDATA%\fr.murmur.desktop\modeles\" >nul
if not exist C:\murmur-test\reunion2\autres mkdir C:\murmur-test\reunion2\autres
if not exist C:\murmur-test\reunion2\moi mkdir C:\murmur-test\reunion2\moi
copy /y C:\murmur-test\voix\dialogue.wav C:\murmur-test\reunion2\autres\essai.wav >nul
copy /y C:\murmur-test\reunion\moi\essai.wav C:\murmur-test\reunion2\moi\essai.wav >nul
"%LOCALAPPDATA%\murmur\murmur.exe" --process-meeting C:\murmur-test\reunion2 > C:\murmur-test\proc.json 2> C:\murmur-test\build.log
echo %ERRORLEVEL% > C:\murmur-test\build.done
