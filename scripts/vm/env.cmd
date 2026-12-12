@echo off
rem Environnement de compilation klythi (Windows ARM64), repris de la recette CI de Handy.
set VS=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools
call "%VS%\VC\Auxiliary\Build\vcvarsarm64.bat" >nul
set CARGO_HOME=C:\rust\cargo
set RUSTUP_HOME=C:\rust\rustup
set PATH=C:\rust\cargo\bin;%VS%\VC\Tools\Llvm\ARM64\bin;%VS%\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;%VS%\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%PATH%
set CMAKE_GENERATOR=Ninja
set CC=clang-cl
set CXX=clang-cl
set CMAKE_C_COMPILER=clang-cl
set CMAKE_CXX_COMPILER=clang-cl
set CMAKE_C_COMPILER_TARGET=aarch64-pc-windows-msvc
set CMAKE_CXX_COMPILER_TARGET=aarch64-pc-windows-msvc
set CL=/EHsc
set RC=llvm-rc
if not defined KLYTHI_ARM_ARCH set KLYTHI_ARM_ARCH=armv8.2-a+dotprod+fp16
set TRANSCRIBE_CMAKE_ARGS=-DGGML_NATIVE=OFF -DGGML_OPENMP=OFF -DGGML_CPU_ARM_ARCH=%KLYTHI_ARM_ARCH%
for /d %%d in ("%VS%\VC\Redist\MSVC\*") do if exist "%%d\arm64" for /d %%c in ("%%d\arm64\Microsoft.VC*.CRT") do set KLYTHI_VC_REDIST_DIRS=%%c
for /d %%d in ("C:\Program Files (x86)\Windows Kits\10\bin\10.0.*") do if exist "%%d\arm64\signtool.exe" set TAURI_WINDOWS_SIGNTOOL_PATH=%%d\arm64\signtool.exe
rem Essai local : pas de LTO, pour une compilation plus courte que celle de la CI.
set CARGO_PROFILE_RELEASE_LTO=false
set CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
rem Compte SYSTEM : son profil vit sous System32, redirigé pour les outils 32 bits (CMake ne retrouve
rem plus ses fichiers). Dossiers de travail hors de System32.
if not exist C:\b\local mkdir C:\b\local
if not exist C:\b\roaming mkdir C:\b\roaming
if not exist C:\b\tmp mkdir C:\b\tmp
set LOCALAPPDATA=C:\b\local
set APPDATA=C:\b\roaming
set TEMP=C:\b\tmp
set TMP=C:\b\tmp
