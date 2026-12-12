# AGENTS.md

Guidance for AI coding assistants working in this repository.

## What this is

Klythi: local dictation and meeting notes for Windows and macOS, one Tauri 2
app (Rust backend, React and TypeScript frontend). A fork of Handy 0.10.2; the
macOS Swift app named murmur is the design reference and lives in another
repository. Klythi was itself called murmur until version 1.0.0: the Git
branch (`murmur`) keeps that name; the repository is `samuelboulery/klythi`
(`murmur-desktop` before, GitHub redirects).

- **Names**: shown as `Klythi`; Cargo package and binary `klythi` (`klythi.exe`), library
  `klythi_lib`, identifier `app.klythi.desktop`. Never `fr.murmur`: that is the
  Swift app, whose identifier and folders this app must not share.
  `handy-keys`, `handy-recorder` and `@handy-computer/models` are real
  dependencies and keep their names.
- **pnpm only** (`pnpm install --frozen-lockfile`, `pnpm build`). Never npm,
  yarn or bun to install.
- Nothing is ever pushed to `upstream` (Handy). Handy's self-update is off
  (`FORK_UPDATES_DISABLED`).
- Never launch the app on the developer's Mac to try it: it grabs global
  shortcuts and the microphone. Windows builds and checks happen in the VM,
  see `scripts/vm/README.md`. Never record from a microphone in development.

## Layout

```
crates/klythi-core    pure logic, no Tauri: library format (the Swift app's:
                      French JSON keys, same file names), voices, voiceprints,
                      modes, replacements, editing, detection, questions, export
crates/klythi-voix    helper binary, the only one linking sherpa-onnx
                      (speaker turns and voiceprints); protocol in its README
src-tauri/src
  api/<domain>.rs     every command of the contract, typed by specta,
                      errors as ApiError { code, message }
  meetings/           recorder (two tracks), pipeline, voices, manager, headless
  text_model/         bundled llama-server: start, health, idle stop, fallback
  platform/           per-OS seams (who holds the microphone, foreground app,
                      selected text, window styles), Windows and macOS
  shortcut/           global shortcuts (dictation, modes, marker, notebook)
  klythi_settings.rs  everything Klythi adds to the settings, one struct
src
  styles/tokens.css   design tokens (dark only), the Swift app's Theme
  ui/                 primitives (Page, Carte, Rangee, Bouton, ...)
  app/                shell: title strip, sidebar, section routing
  ecrans/<rubrique>/  the six screens: dictees, modes, transcriptions,
                      reunions, reglages, modeles
  fenetres/           small windows: pastille, carnet, panneau
  overlay/            the dictation HUD window
  dev/                simulated backend (mock.ts, fixtures/) and the gallery
```

Read before writing:

- `docs/contrat.md`: every command and event between Rust and the interface.
  A command changes there first.
- `docs/interface.md`: the design rules, tokens and primitives. A screen uses
  primitives and tokens only; texts live in one i18next namespace per section,
  `fr` and `en`, French by default.

## Checks (run before committing)

```bash
# Interface (no Tauri, simulated backend, headless)
pnpm exec tsc --noEmit && pnpm lint && pnpm check:da && pnpm check:translations
pnpm test:ui

# Core
cd crates/klythi-core && cargo fmt -- --check && cargo clippy --all-targets -- -D warnings && cargo test

# App
cd src-tauri && CMAKE_POLICY_VERSION_MINIMUM=3.5 cargo test --lib
cd src-tauri && cargo clippy -- -D warnings && cargo fmt -- --check
```

- Regenerate `src/bindings.ts` after any change to a command, an event or a
  DTO, without launching the app:
  `cd src-tauri && cargo test --lib export_bindings -- --ignored`.
- A command the interface calls needs its answer in `src/dev/fixtures/`
  (one entry per command in `index.ts`); a missing one fails the tests by name.
- CI: `.github/workflows/verifier.yml` (core and interface, each push) and
  `construire.yml` (the three installers, started by hand). See `BUILD.md`.

## Rules

- **Rust**: `thiserror` in the crates, explicit errors, no `unwrap` outside
  tests, a `// SAFETY:` comment on every `unsafe`. Nothing blocks Tauri's main
  thread: slow commands are `async` or use `spawn_blocking`.
- **Privacy**: no meeting text, title or name in the logs; test data is made
  up and neutral.
- **Interface**: strict TypeScript, functional components, no hardcoded
  strings in JSX (ESLint enforces it), path alias `@/` for `./src/`. One solid
  blue button per page header, no red, no color outside the tokens
  (`pnpm check:da`).
- **Helper binaries** are staged, not committed: `llama-server` under
  `src-tauri/resources/llama/<target>/` by `node scripts/fetch-sidecars.mjs
--target <target>` (pinned in `scripts/sidecars.lock.json`), `klythi-voix`
  under `src-tauri/resources/voix/`. Windows ARM64 ships the x64 `klythi-voix`
  and both llama builds (the ARM64 one crashes on some machines; the app falls
  back and remembers).
- **Commits**: conventional prefixes (`feat:`, `fix:`, `docs:`, `refactor:`,
  `chore:`, `test:`, `ci:`), in French, about why.

## Headless flags (checks without a window)

| Flag                                     | What it does                                                                                       |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `--transcribe-file <wav> --json`         | transcribes one file                                                                               |
| `--process-meeting <dir>`                | transcribes a recorded meeting into the library, prints counts (never text), with a `voices` block |
| `--record-meeting <s> --skip-microphone` | records the system sound only                                                                      |
| `--text-model-check [gguf]`              | starts the bundled text engine, asks one question, prints timings                                  |
| `--platform-check`                       | prints what the platform seams answer, opens no device                                             |

Remote control of a running instance (kept from Handy): `--toggle-transcription`,
`--toggle-post-process`, `--cancel`, `--start-hidden`, `--no-tray`, `--debug`.
Debug page: `Ctrl+Shift+D` (`Cmd+Shift+D` on macOS).

## Error notices

`notices::raise` is the one way to report a failure that happens while the user isn't looking at the settings window. Don't add a new event, toast or overlay state for one. A new error should take a few lines and need no new UI.

**Adding a new error:**

1. Add a `NoticeCode` in `src-tauri/src/notices.rs`, with its level in `NoticeCode::level` and its title in `NoticeCode::tray_title`. **Error** means nothing came out, or Klythi can't do its job. **Warning** means the user got a result, but not the one they set up.
2. Add the title as `errors.<name>Title` in `src/i18n/locales/fr/translation.json` and `en/translation.json` (`pnpm check:translations` fails otherwise). The `Title` suffix is what makes `build.rs` give the tray `strings.<name>_title`. A dictation title has to fit the overlay pill, at most 215px of 12px text.
3. Map the code to its title and optional explanation in `NOTICE_DISPLAY` in `src/lib/notices.ts`. TypeScript won't compile until you do.
4. Call `notices::raise` where the failure happens, and regenerate `bindings.ts`
   (`cd src-tauri && cargo test --lib export_bindings -- --ignored`):

```rust
notices::raise(
    app,
    Notice::new(NoticeCode::PasteFailed, NoticeSource::Dictation),
);
```

**Rules:**

- Rust sends codes, never display strings. Use `with_detail` for what only Rust knows, such as a model name or a raw error.
- Klythi keeps one notice per `NoticeSource`, and a newer one replaces it. A notice ends when its source next succeeds or when the user dismisses it in the footer. When a source next succeeds, call `notices::clear` before raising anything about that session, or the clear wipes the session's own notice.
- A message from the frontend goes through `notify` in `stores/noticeStore.ts`, the app's only toast. Without a `key` it's a click's result and ends with its pop-up, such as a failed copy. With one it stays in the footer until dismissed or cleared, such as a file Klythi can't read. It's text the frontend already translated, so it needs no `NoticeCode`, and it doesn't show in the tray.
- A dictation notice replaces the overlay, so call `raise` instead of hiding the overlay. If a newer session owns the overlay by then, call `raise_without_overlay`.
- A raised notice pops up in the window as a toast. Its X dismisses the notice; otherwise the toast times out and the notice stays in the tray and footer, where the user can bring it back up. During onboarding it pops up below the top bar, and the footer lists it once onboarding ends. Only dictation notices show on the overlay.
