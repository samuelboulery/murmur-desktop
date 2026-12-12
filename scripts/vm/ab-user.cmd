@echo off
del C:\klythi-test\ab.done 2>nul
set D=%LOCALAPPDATA%\klythi
copy /y C:\klythi-test\klythi-base.exe "%D%\klythi-base.exe" >nul
for %%r in (1 2 3) do (
  "%D%\klythi-base.exe" --transcribe-file C:\klythi-test\court-8s.wav --json --repeat 6 > C:\klythi-test\ab-base-%%r.json 2>nul
  "%D%\klythi.exe" --transcribe-file C:\klythi-test\court-8s.wav --json --repeat 6 > C:\klythi-test\ab-new-%%r.json 2>nul
)
del "%D%\klythi-base.exe"
echo fini > C:\klythi-test\ab.done
