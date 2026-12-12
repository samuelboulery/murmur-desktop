@echo off
rem klythi --platform-check dans la session du compte test (le bureau, la fenêtre
rem au premier plan et les sessions audio de l'utilisateur ne se voient pas depuis
rem le compte SYSTEM). N'ouvre aucun périphérique ni aucune fenêtre ; le texte
rem sélectionné n'est rendu que par sa longueur.
del C:\klythi-test\build.done 2>nul
set EXE=C:\m\src-tauri\target\release\klythi.exe
if exist "%LOCALAPPDATA%\klythi\klythi.exe" if "%KLYTHI_INSTALLED%"=="1" set EXE=%LOCALAPPDATA%\klythi\klythi.exe
"%EXE%" --platform-check > C:\klythi-test\platform.json 2> C:\klythi-test\platform.log
echo %ERRORLEVEL% > C:\klythi-test\build.done
