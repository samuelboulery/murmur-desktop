@echo off
rem Builds crates\murmur-voix for x86_64-pc-windows-msvc (runs emulated on the ARM64 VM). Run it with build.sh.
rem Why: the aarch64 build does not link yet with MSVC 14.44, see crates\murmur-voix\README.md.
rem Needs the crate in C:\m\crates\murmur-voix and the x64 sherpa-onnx archive in C:\m\voix-archive-x64.
del C:\murmur-test\build.done 2>nul
set VS=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools
call "%VS%\VC\Auxiliary\Build\vcvarsarm64_amd64.bat" >nul
set CARGO_HOME=C:\rust\cargo
set RUSTUP_HOME=C:\rust\rustup
set PATH=C:\rust\cargo\bin;%VS%\VC\Tools\Llvm\ARM64\bin;%PATH%
set CC=clang-cl
set CXX=clang-cl
set CL=/EHsc
set CARGO_PROFILE_RELEASE_LTO=false
set CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
set CARGO_TARGET_DIR=C:\m\target-x64
set SHERPA_ONNX_ARCHIVE_DIR=C:\m\voix-archive-x64
cd /d C:\m\crates\murmur-voix
rustup target add x86_64-pc-windows-msvc > C:\murmur-test\build.log 2>&1
cargo build --release --locked --target x86_64-pc-windows-msvc >> C:\murmur-test\build.log 2>&1
if errorlevel 1 goto fin
dumpbin /dependents %CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\release\murmur-voix.exe >> C:\murmur-test\build.log 2>&1
%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\release\murmur-voix.exe --version >> C:\murmur-test\build.log 2>&1
:fin
echo %ERRORLEVEL% > C:\murmur-test\build.done
