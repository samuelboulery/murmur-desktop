@echo off
rem murmur --platform-check dans la session du compte test (le bureau, la fenêtre
rem au premier plan et les sessions audio de l'utilisateur ne se voient pas depuis
rem le compte SYSTEM). N'ouvre aucun périphérique ni aucune fenêtre ; le texte
rem sélectionné n'est rendu que par sa longueur.
del C:\murmur-test\build.done 2>nul
set EXE=C:\m\src-tauri\target\release\murmur.exe
if exist "%LOCALAPPDATA%\murmur\murmur.exe" if "%MURMUR_INSTALLED%"=="1" set EXE=%LOCALAPPDATA%\murmur\murmur.exe
"%EXE%" --platform-check > C:\murmur-test\platform.json 2> C:\murmur-test\platform.log
echo %ERRORLEVEL% > C:\murmur-test\build.done
