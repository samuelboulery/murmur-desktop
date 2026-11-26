@echo off
del C:\murmur-test\ab.done 2>nul
set D=%LOCALAPPDATA%\murmur
copy /y C:\murmur-test\handy-base.exe "%D%\handy-base.exe" >nul
for %%r in (1 2 3) do (
  "%D%\handy-base.exe" --transcribe-file C:\murmur-test\court-8s.wav --json --repeat 6 > C:\murmur-test\ab-base-%%r.json 2>nul
  "%D%\handy.exe" --transcribe-file C:\murmur-test\court-8s.wav --json --repeat 6 > C:\murmur-test\ab-new-%%r.json 2>nul
)
del "%D%\handy-base.exe"
echo fini > C:\murmur-test\ab.done
