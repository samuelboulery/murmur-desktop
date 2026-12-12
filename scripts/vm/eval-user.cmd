@echo off
rem Mesure la coupe courte : chaque morceau transcrit entier, puis coupe aux pauses (deux seuils).
del C:\klythi-test\eval.done 2>nul
set EXE=%LOCALAPPDATA%\klythi\klythi.exe
if not exist C:\klythi-test\eval mkdir C:\klythi-test\eval
del /q C:\klythi-test\eval\* 2>nul
for %%f in (C:\klythi-test\lot2\moi\0*.wav) do (
  set KLYTHI_EAGER_CUTS=
  "%EXE%" --transcribe-file %%f --json > C:\klythi-test\eval\%%~nf-entier.json 2> C:\klythi-test\eval\%%~nf-entier.err
  set KLYTHI_EAGER_CUTS=3,0.4,1
  "%EXE%" --transcribe-file %%f --json > C:\klythi-test\eval\%%~nf-p04.json 2> C:\klythi-test\eval\%%~nf-p04.err
  set KLYTHI_EAGER_CUTS=3,0.7,1
  "%EXE%" --transcribe-file %%f --json > C:\klythi-test\eval\%%~nf-p07.json 2> C:\klythi-test\eval\%%~nf-p07.err
)
echo fini > C:\klythi-test\eval.done
