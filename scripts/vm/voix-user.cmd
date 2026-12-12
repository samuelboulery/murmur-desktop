@echo off
rem Builds and tests crates\klythi-voix in the session of the test account (run it with build.sh).
rem Needs: the crate copied to C:\m\crates\klythi-voix (without target\) and the sherpa-onnx
rem archive in C:\m\voix-archive (see crates\klythi-voix\README.md, "Windows").
del C:\klythi-test\build.done 2>nul
call C:\klythi-test\env.cmd
set SHERPA_ONNX_ARCHIVE_DIR=C:\m\voix-archive
cd /d C:\m\crates\klythi-voix
cargo build --release --locked > C:\klythi-test\build.log 2>&1
if errorlevel 1 goto fin
cargo test --locked >> C:\klythi-test\build.log 2>&1
if errorlevel 1 goto fin
dumpbin /dependents target\release\klythi-voix.exe >> C:\klythi-test\build.log 2>&1
target\release\klythi-voix.exe --version >> C:\klythi-test\build.log 2>&1
:fin
echo %ERRORLEVEL% > C:\klythi-test\build.done
