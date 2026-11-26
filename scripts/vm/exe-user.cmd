@echo off
rem Recompile l'exécutable seul (sans installeur), dans la session du compte test.
del C:\murmur-test\build.done 2>nul
call C:\murmur-test\env.cmd
cd /d C:\m\src-tauri
echo {"build":{"beforeBuildCommand":""}} > C:\m\src-tauri\tauri.vm.conf.json
cargo tauri build --no-bundle --config tauri.vm.conf.json > C:\murmur-test\build.log 2>&1
echo %ERRORLEVEL% > C:\murmur-test\build.done
