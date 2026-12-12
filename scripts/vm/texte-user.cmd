@echo off
rem klythi --text-model-check dans la session du compte test : lance llama-server embarqué avec Qwen3, pose une question fixe, rend un JSON.
del C:\klythi-test\build.done 2>nul
C:\m\src-tauri\target\release\klythi.exe --text-model-check C:\klythi-test\modeles\Qwen3-1.7B-Q4_K_M.gguf > C:\klythi-test\texte.json 2> C:\klythi-test\build.log
echo %ERRORLEVEL% > C:\klythi-test\build.done
