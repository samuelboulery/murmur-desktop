@echo off
rem murmur --text-model-check dans la session du compte test : lance llama-server embarqué avec Qwen3, pose une question fixe, rend un JSON.
del C:\murmur-test\build.done 2>nul
C:\m\src-tauri\target\release\murmur.exe --text-model-check C:\murmur-test\modeles\Qwen3-1.7B-Q4_K_M.gguf > C:\murmur-test\texte.json 2> C:\murmur-test\build.log
echo %ERRORLEVEL% > C:\murmur-test\build.done
