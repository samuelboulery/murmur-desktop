@echo off
rem Builds and tests crates\murmur-voix in the session of the test account (run it with build.sh).
rem Needs: the crate copied to C:\m\crates\murmur-voix (without target\) and the sherpa-onnx
rem archive in C:\m\voix-archive (see crates\murmur-voix\README.md, "Windows").
del C:\murmur-test\build.done 2>nul
call C:\murmur-test\env.cmd
set SHERPA_ONNX_ARCHIVE_DIR=C:\m\voix-archive
cd /d C:\m\crates\murmur-voix
cargo build --release --locked > C:\murmur-test\build.log 2>&1
if errorlevel 1 goto fin
cargo test --locked >> C:\murmur-test\build.log 2>&1
if errorlevel 1 goto fin
dumpbin /dependents target\release\murmur-voix.exe >> C:\murmur-test\build.log 2>&1
target\release\murmur-voix.exe --version >> C:\murmur-test\build.log 2>&1
:fin
echo %ERRORLEVEL% > C:\murmur-test\build.done
