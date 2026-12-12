# Building Klythi for Windows ARM64 in the UTM virtual machine

The recipe used on 2026-11-26, from the Mac that hosts the VM named `Windows`.

In the VM, once: Visual Studio Build Tools 2022 (C++ workload, ARM64 tools,
Windows 11 SDK, Clang, CMake), Rust stable for `aarch64-pc-windows-msvc` under
`C:\rust`, and `cargo install tauri-cli --version 2.11.4 --locked`. The
installer template in `src-tauri/nsis` needs that exact tauri-cli version.

For each build, on the Mac:

1. `pnpm build` (the VM has no Node; the built `dist/` travels with the code).
2. Archive the tree with `COPYFILE_DISABLE=1 tar`, push it with
   `utmctl file push`, extract it to `C:\m`.
3. Push `env.cmd` and `build-user.cmd` to `C:\klythi-test`, then run
   `build-user.cmd` as a scheduled task of the logged-in user
   (`schtasks /create ... /ru test /it`, then `schtasks /run`).

Run the build in the user's session, not through the guest agent. The agent
runs as SYSTEM, whose profile lives under `System32`: 32-bit tools (CMake's
try-compile, NSIS) are redirected away from it and fail with "no such file".

`env.cmd` turns LTO off: a first build takes about 6 minutes on 4 cores. The
installer lands in `C:\m\src-tauri\target\release\bundle\nsis`.

The installer puts the app in `%LOCALAPPDATA%\klythi` (`klythi.exe`); its
settings, models and logs live under `%APPDATA%\app.klythi.desktop` and
`%LOCALAPPDATA%\app.klythi.desktop`.

Headless check, no microphone needed:
`klythi.exe --transcribe-file some.wav --json`.

## Checking the platform seams in the VM

`klythi.exe --platform-check` prints, as one JSON object, what
`src-tauri/src/platform/` answers: the processes holding the microphone, the
foreground app and its window, the number of running apps, the length of the
selected text (never the text). It opens no device and no window. Run it in
the user's session, where the desktop and the audio sessions are:
`build.sh platform-user.cmd`, then read `C:\klythi-test\platform.json`.

`platform-essai-user.cmd` checks the positive paths without a microphone: a
selection in Notepad (`selected_text_chars` is its length), then the registry
fallback of `mic_users` with a made-up consent entry for `explorer.exe`, which
it removes at the end. A real capture session can only be seen with a real
call: leave that to a person.

## Checking the meetings in the VM

The VM's sound comes out of the Mac and its line-in is the Mac's microphone:
mute the VM first and keep the microphone closed.

- `rec-user.cmd`: mutes the output (`mute.ps1 on`), plays a WAV and runs
  `klythi.exe --record-meeting 10 --skip-microphone`. WASAPI's loopback still
  captures a muted output at full level. The JSON it prints gives each track's
  length and peak. Unmute with `mute.ps1 off` when done.
- `proc-user.cmd`: `klythi.exe --process-meeting <dir>` transcribes
  `<dir>/autres/*.wav` and `<dir>/moi/*.wav` into the library and prints counts,
  never text. Run the installed `klythi.exe`: the one in `target\release` has no
  `resources\models` next to it.
- `ui.sh <name> [x y ...]`: clicks at screen points in the user's session, then
  pulls a screenshot. The task runs under `conhost.exe --headless` so no
  console window covers the app.

- `fen.sh [x y ...]`: clicks, then lists the windows of `klythi.exe` for three
  seconds (title, class, frame, visible) and the foreground window. The small
  windows (pastille, carnet, panneau) are protected from screen capture
  (`content_protected`), so a screenshot never shows them even when they are
  on screen: check them by their frame.

The VM blue-screened once (2026-11-27, bug check 0x7E in `viogpudo.sys`, UTM's
display driver) a few seconds after the panneau opened and a screenshot was
taken. The fault is in the VM's driver, not in Klythi; expect it again and
mute the output again after the reboot (`mute.ps1 state`).

Do not click "Record a meeting" in the VM: it opens the line-in, and disabling
that endpoint with `Disable-PnpDevice` does not stop a running app from opening
it.

## Building klythi-voix (helper binary)

`voix-user.cmd` builds, tests and dumps the dependencies of
`crates/klythi-voix` for Windows ARM64 (`build.sh voix-user.cmd`). It needs the
crate in `C:\m\crates\klythi-voix` and the sherpa-onnx archive in
`C:\m\voix-archive`; models and a test WAV go in `C:\klythi-test\voix`.

State on 2026-11-27: the ARM64 build fails at link time (unresolved
`__std_find_trivial_1` and 23 more, see the crate README). `voix-x64-user.cmd`
builds the x86_64 binary instead, which runs emulated in the VM and gives the
same results as the Mac.

## Full installer and end-to-end checks (2026-11-27)

`installeur-user.cmd` builds the NSIS installer with the helper binaries in it.
Before it: stage `llama-server` for both Windows targets on the Mac
(`node scripts/fetch-sidecars.mjs --target win-arm64`, then `win-x64`), push
`src-tauri/resources/llama/` with the tree, and build `klythi-voix` once with
`voix-x64-user.cmd`. `env.cmd` points `LOCALAPPDATA` and `APPDATA` at `C:\b`
for the build: set them back before installing or launching the app from the
same script.

- `texte-user.cmd`: `klythi.exe --text-model-check <gguf>`, reads
  `C:\klythi-test\texte.json`. On this VM the ARM64 llama build crashes and the
  app falls back to x64 by itself.
- `voix-proc-user.cmd`: puts the two voice models in the app's `modeles`
  folder and runs `--process-meeting` on a two-voice test dialogue. Expect
  `"voices":{"tool":"separated","speakers":2}`.
- `ui.ps1` also types and scrolls: `ui.sh <name> 400 300 "k=text" "k={ENTER}"
  "w=-1200"` (`k=` is a SendKeys string, `w=` a wheel delta at the cursor,
  negative scrolls down). `^` is eaten by `cmd`: select a field with
  `{HOME}+{END}` instead of `^a`.

The transcription models live in the Hugging Face cache of the `test` account
(`C:\Users\test\.cache\huggingface`), not in the app's data folder: a fresh
data folder only needs the model chosen again in Models.
