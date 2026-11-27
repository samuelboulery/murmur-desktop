@echo off
rem Mesure la coupe courte : chaque morceau transcrit entier, puis coupe aux pauses (deux seuils).
del C:\murmur-test\eval.done 2>nul
set EXE=%LOCALAPPDATA%\murmur\murmur.exe
if not exist C:\murmur-test\eval mkdir C:\murmur-test\eval
del /q C:\murmur-test\eval\* 2>nul
for %%f in (C:\murmur-test\lot2\moi\0*.wav) do (
  set MURMUR_EAGER_CUTS=
  "%EXE%" --transcribe-file %%f --json > C:\murmur-test\eval\%%~nf-entier.json 2> C:\murmur-test\eval\%%~nf-entier.err
  set MURMUR_EAGER_CUTS=3,0.4,1
  "%EXE%" --transcribe-file %%f --json > C:\murmur-test\eval\%%~nf-p04.json 2> C:\murmur-test\eval\%%~nf-p04.err
  set MURMUR_EAGER_CUTS=3,0.7,1
  "%EXE%" --transcribe-file %%f --json > C:\murmur-test\eval\%%~nf-p07.json 2> C:\murmur-test\eval\%%~nf-p07.err
)
echo fini > C:\murmur-test\eval.done
