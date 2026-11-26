# Building murmur for Windows ARM64 in the UTM virtual machine

The recipe used on 2026-11-26, from the Mac that hosts the VM named `Windows`.

In the VM, once: Visual Studio Build Tools 2022 (C++ workload, ARM64 tools,
Windows 11 SDK, Clang, CMake), Rust stable for `aarch64-pc-windows-msvc` under
`C:\rust`, and `cargo install tauri-cli --version 2.11.4 --locked`. The
installer template in `src-tauri/nsis` needs that exact tauri-cli version.

For each build, on the Mac:

1. `pnpm build` (the VM has no Node; the built `dist/` travels with the code).
2. Archive the tree with `COPYFILE_DISABLE=1 tar`, push it with
   `utmctl file push`, extract it to `C:\m`.
3. Push `env.cmd` and `build-user.cmd` to `C:\murmur-test`, then run
   `build-user.cmd` as a scheduled task of the logged-in user
   (`schtasks /create ... /ru test /it`, then `schtasks /run`).

Run the build in the user's session, not through the guest agent. The agent
runs as SYSTEM, whose profile lives under `System32`: 32-bit tools (CMake's
try-compile, NSIS) are redirected away from it and fail with "no such file".

`env.cmd` turns LTO off: a first build takes about 6 minutes on 4 cores. The
installer lands in `C:\m\src-tauri\target\release\bundle\nsis`.

Headless check, no microphone needed:
`handy.exe --transcribe-file some.wav --json`.
