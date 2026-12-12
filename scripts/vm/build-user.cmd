@echo off
rem Lancé dans la session du compte test : le compte SYSTEM range le cache de Tauri sous System32,
rem où NSIS (32 bits) ne retrouve pas ses fichiers.
del C:\klythi-test\build.done 2>nul
call C:\klythi-test\env.cmd
cd /d C:\m\src-tauri
echo {"build":{"beforeBuildCommand":""}} > C:\m\src-tauri\tauri.vm.conf.json
cargo tauri build --bundles nsis --config tauri.vm.conf.json > C:\klythi-test\build.log 2>&1
echo %ERRORLEVEL% > C:\klythi-test\build.done
