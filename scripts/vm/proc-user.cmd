@echo off
rem Transcrit la réunion d'essai (deux pistes) et la range dans la bibliothèque.
del C:\klythi-test\build.done 2>nul
"%LOCALAPPDATA%\klythi\klythi.exe" --process-meeting C:\klythi-test\reunion > C:\klythi-test\proc.json 2> C:\klythi-test\proc.err
echo %ERRORLEVEL% > C:\klythi-test\build.done
