@echo off
rem Transcrit la réunion d'essai (deux pistes) et la range dans la bibliothèque.
del C:\murmur-test\build.done 2>nul
"%LOCALAPPDATA%\murmur\murmur.exe" --process-meeting C:\murmur-test\reunion > C:\murmur-test\proc.json 2> C:\murmur-test\proc.err
echo %ERRORLEVEL% > C:\murmur-test\build.done
