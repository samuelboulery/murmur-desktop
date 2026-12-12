@echo off
rem Installeur NSIS complet (ARM64) dans la session du compte test : klythi-voix x64 et llama-server des deux cibles embarqués.
del C:\klythi-test\build.done 2>nul
call C:\klythi-test\env.cmd
if not exist C:\m\src-tauri\resources\voix mkdir C:\m\src-tauri\resources\voix
copy /y C:\m\target-x64\x86_64-pc-windows-msvc\release\klythi-voix.exe C:\m\src-tauri\resources\voix\ >nul
if errorlevel 1 (echo klythi-voix.exe absent > C:\klythi-test\build.log & echo 9 > C:\klythi-test\build.done & exit /b 9)
cd /d C:\m\src-tauri
echo {"build":{"beforeBuildCommand":""}} > C:\m\src-tauri\tauri.vm.conf.json
cargo tauri build --bundles nsis --config tauri.vm.conf.json > C:\klythi-test\build.log 2>&1
echo %ERRORLEVEL% > C:\klythi-test\build.done
