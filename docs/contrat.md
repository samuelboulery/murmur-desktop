# Klythi contract

Every command, type and event the screens need, in `src-tauri/src/api/`
(one file per domain) and `src-tauri/src/klythi_settings.rs`, registered in
`specta_builder()` (`lib.rs`) and exported to `src/bindings.ts`. Bodies are
stubs that return `ApiError { code: "not_implemented" }`. The Rust doc comments
are the reference; this page is the map.

Rules for whoever fills a stub: keep the signature (add `AppHandle` or
`State<...>` parameters freely, they do not reach the bindings; turning a
command `async` does not change them either), return `ApiError`, and change
this page and `bindings.ts` in the same commit as any change of shape. Remove
the module's `#[allow(dead_code, unused_variables)]` in `api/mod.rs` once its
last stub is filled.

## Owners

| Owner | Files | Scope |
| --- | --- | --- |
| T | `text_model.rs`, `aux_models.rs` | llama-server, catalog, Ollama, downloads |
| R | `recording.rs`, `windows.rs` (pastille, carnet), `platform/` | recording, pause, markers, notebook, call detection, window styles |
| D | `dictation.rs`, `modes.rs`, `history.rs`, HUD in `windows.rs` | dictation, modes, history, HUD |
| P | `voices.rs` | voice separation and memory, `klythi-voix`, titles, questions |
| L | `library.rs`, `files.rs`, `export.rs` | library, editor, file queue, exports |
| orchestrator | `settings.rs`, `lib.rs`, `klythi_settings.rs`, `Cargo.toml`, capabilities, main and panneau in `windows.rs` | wiring |

Screens and windows: Dictations, Modes, Transcriptions, Meetings, Models,
Settings (main window), HUD (`recording_overlay`), pastille, carnet, panneau.

## Errors

One type for every new command:

```ts
type ApiError = { code: ApiErrorCode; message: string }
```

`code` is stable and is what the interface branches on and translates:
`not_implemented`, `not_found`, `invalid_input`, `busy`, `no_text_model`,
`no_transcription_model`, `missing_model`, `missing_tool`,
`permission_denied`, `unsupported`, `cancelled`, `io`, `network`, `internal`.
`message` is English, for the log and a detail line. Commands already in the
fork return `Result<_, string>` and keep it until they are retired.

## Decisions

1. **Library folder.** The Tauri app data folder of `app.klythi.desktop` on
   both systems: `%APPDATA%\app.klythi.desktop\bibliotheque` on Windows (with
   `enregistrements`, `modeles`, `voix.empreintes` next to it),
   `~/Library/Application Support/app.klythi.desktop/` on macOS. No migration
   from `fr.murmur.windows`: only test data ever lived there.
   Never `~/Library/Application Support/murmur` (the Swift app Sam uses every
   day), and never the Swift app's variables `MURMUR_BIBLIOTHEQUE`,
   `MURMUR_REGLAGES`, `MURMUR_LLAMA`. Why: two apps writing one library would
   corrupt the one in daily use.
2. **Undo stack.** In the process's memory, one per open project
   (`open_project` creates it, `close_project` drops it), at most 100
   snapshots of segments, summary and actions; consecutive `set_text` on one
   segment are one step; each edit is saved at once; nothing survives a
   restart; no redo. Why: the Mac does the same, and a stack on disk would need
   a format for no user benefit.
3. **Long work.** One typed progress event per family, the whole state each
   time: `MeetingsState` (already emitted by `meetings/`: the recording's clock
   and levels, then each job of a library project: transcription, voices,
   summary, re-summary), `FileJobsChanged` (the file queue), `ModelDownload`
   (text and voice models). Handy's transcription models keep their
   `model-download-*` events. Why: the interface keeps one store per family and
   never merges partial updates.
4. **No online text service.** The text model is the bundled engine,
   Ollama, or Apple Intelligence on the Mac (on the device). Handy's providers (OpenAI and the others) are not a source:
   nothing dictated or recorded leaves the machine unless the user points
   Ollama at another one. A store that says `remote` reads as `local`, and
   Handy's post-processing never turns on. Why: the app promises that nothing
   leaves the computer, and its Store listing says so.
5. **One error type** (`ApiError`), because the fork's commands return bare
   strings the interface cannot branch on.

## Settings (`settings.rs`, orchestrator)

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `get_klythi_settings() -> KlythiSettings` | reads | | | every screen |
| `set_klythi_settings(settings) -> KlythiSettings` | checks, saves whole, returns as kept | `invalid_input` (first field refused) | `KlythiSettingsChanged`, `ModesChanged` | Settings, Modes, Models, Meetings |

Event `KlythiSettingsChanged { settings }`: after any write, including the
ones commands make (modes, detection rules, pastille anchor).

`KlythiSettings` (field `klythi` of `AppSettings`, `#[serde(default)]` on
every struct, defaults from the Mac):

| Field | Default |
| --- | --- |
| `modes: Mode[]` | the four shipped modes (below) |
| `active_mode_id: string \| null` | null (first of the list) |
| `dictation.next_mode_shortcut` | null |
| `dictation.keep_history` | true |
| `dictation.history_days` | 0 (never to trash), max 3650 |
| `dictation.trash_days` | 30, 1 to 365 |
| `meeting.detect_calls` | false |
| `meeting.process_after_stop` | true |
| `meeting.pastille_anchor` | `auto` |
| `meeting.recognize_voices` | true |
| `meeting.summary_instructions` | "" (max 1000, template `perso`) |
| `meeting.always_record_apps`, `never_record_apps` | [] |
| `meeting.marker_shortcut`, `notebook_shortcut` | `alt+m`, `alt+n` (`option+` on macOS) |
| `meeting.carnet_frame` | null |
| `text_model.source` | `local` (the Mac app defaults to `apple`; klythi to the source every platform has) |
| `text_model.local_model` | `gemma-4-E2B-it-Q4_0.gguf`, or an absolute `.gguf` path |
| `text_model.ollama_url` | `http://127.0.0.1:11434` |
| `text_model.ollama_model` | "" |
| `files.language` | null (the dictation's) |
| `files.auto_cleanup` | false |
| `files.auto_export`, `auto_export_formats`, `auto_export_dir` | false, `["txt"]`, null (next to the media) |
| `files.export_options` | `ExportOptions` defaults |

Kept in `AppSettings` with their commands: language, shortcut and
hold-or-toggle, paste, sounds, microphone, filler words, replacements
(`text_replacements`), vocabulary, HUD style and position, history limit,
audio retention, `meeting_template`, `meeting_notes_dir`,
`meeting_auto_summary`, post-processing provider, URL, model and keys.

## Dictation and HUD (`dictation.rs`, D)

| Command | Does | Called from |
| --- | --- | --- |
| `get_hud_state() -> HudState` | the HUD now, for a window that opens late | HUD, panneau, Dictations |
| `get_engine_state() -> EngineState` | the transcription engine now | panneau, Dictations |

Events:
- `HudState { phase, mode_name, mode_id, preview, mode_list, listening_since_ms, audio_ms }`
  on every change, to every window. `phase`: `hidden`, `listening { locked }`,
  `transcribing`, `formatting`, `error { message }` (3 s, split at the first
  ". " into title and detail). `mode_name` is null for a raw mode (no chip, no
  tint, as on the Mac); `mode_id` is the dictation's mode, raw ones included,
  and marks it in the list. `mode_list`: show the list of modes for 2 s after
  `next_mode` during a dictation.
- `HudLevel { level }` 0 to 1, at most 30 a second, to `recording_overlay`
  only; 22 bars.
- `EngineState { status, model_name }` when it changes, to every window
  (the Mac's `EtatApp.Moteur`). `status` (`state` tag): `missing` (no model
  selected or not on disk), `loading`, `ready` (loaded, or loads at the first
  press), `busy` (transcribing a dictation or a history retry),
  `failed { message }` (the last load, Handy's English reason). Followed from
  Handy's `model-state-changed`, `model-download-complete`, `model-deleted`,
  `models-updated` and the HUD.

Kept from Handy: `cancel_operation` (Esc), `change_binding`,
`change_shortcut_activation_setting`, `update_text_replacements` (max 200,
whole words, case and accents ignored, applied before the mode),
`update_custom_words`, `change_overlay_position_setting`,
`change_overlay_style_setting`. To retire once `HudState` is emitted: the
untyped `show-overlay`, `hide-overlay`, `mic-level`, `recording-ready`,
`overlay-notice`.

## Modes (`modes.rs`, D)

`Mode { id, name, icon, tint, processing, instructions, apps, context, shortcut }`;
`processing`: `raw`, `cleanup`, `message`, `email`, `note`, `custom`,
`instruction` (the Mac's `brut`, `nettoyage`, `message`, `courriel`, `note`,
`personnalise`, `consigne`). Shipped: `00000001...` "Voix brute" (raw),
`00000002...` "Message", `00000003...` "Courriel", `00000004...` "Note", ids
`0000000N-0000-4000-8000-000000000000` as on the Mac. Limits: 50 modes,
2000 characters of instructions, 2000 per context piece, 20 s for the text
model (then the raw text is pasted). Resolution at key press: the mode of the
pressed mode shortcut, then the first mode whose `apps` holds
`platform::foreground_app()`, then the active mode, then the first.

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `list_modes() -> ModesChanged` | modes and active id | | | Modes, panneau, HUD |
| `create_mode(draft: ModeDraft) -> Mode` | appends | `invalid_input` | `ModesChanged` | Modes |
| `update_mode(mode) -> Mode` | replaces by id | `not_found`, `invalid_input` | `ModesChanged` | Modes |
| `delete_mode(id)` | removes, never the last | `not_found`, `invalid_input` | `ModesChanged` | Modes |
| `reorder_modes(ids)` | new order, every id once | `invalid_input` | `ModesChanged` | Modes |
| `set_active_mode(id)` | mode used when no app claims one | `not_found` | `ModesChanged` | Modes, panneau |
| `next_mode() -> Mode` | next, wrapping; during a dictation only that dictation | | `ModesChanged` or `HudState` | shortcut |
| `list_running_apps() -> AppRef[]` | apps with a window, for the app picker | `unsupported` (macOS) | | Modes, Settings |

Event `ModesChanged { modes, active_id }`. `AppRef { id, name }`: `id` is the
lowercase executable on Windows (`outlook.exe`), the bundle id on macOS.

A mode's `shortcut` is a global shortcut (binding id `mode:<id>`, in
`shortcut/klythi.rs`), set at startup and after every change of the modes or
the settings, lifted by `suspend_all_bindings`. As on the Mac
(`Coordinateur.basculer`): a press opens a dictation in that mode, the next
press pastes it, whatever hold-or-toggle says; ignored while the text is
finished. A shortcut already taken (dictation, next mode, another mode,
marker, notebook; `option` and `alt` are one) or that the keyboard backend
cannot register is refused with `invalid_input`.

To retire (modes replace them): `change_post_process_enabled_setting`,
`add_post_process_prompt`, `update_post_process_prompt`,
`delete_post_process_prompt`, `set_post_process_selected_prompt`.

## History (`history.rs`, D)

`Dictation { id, text, raw_text, timestamp, app_name, app_id, mode_name, language, audio_ms, audio_file, deleted_at }`.
Needs `app_name`, `app_id`, `mode_name`, `raw_text`, `deleted_at` columns in
Handy's SQLite table (a migration of D).

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `list_dictations(query: DictationQuery) -> DictationPage` | page, latest first; `search` in text and app, case and accents ignored; `trashed`; `cursor`, `limit` (50, max 200) | | | Dictations, panneau (`limit: 1`) |
| `get_dictation(id) -> Dictation` | one | `not_found` | | Dictations |
| `trash_dictations(ids)` | sets `deleted_at` | | `Updated` or `Reset` | Dictations |
| `trash_all_dictations()` | whole history to trash | | `Reset` | Dictations |
| `restore_dictation(id) -> Dictation` | out of trash | `not_found` | `Updated` | Dictations |
| `purge_dictation(id)` | for good, with audio | `not_found`, `invalid_input` | `Purged` | Dictations |
| `empty_dictation_trash()` | | | `Reset` | Dictations |
| `copy_dictation(id, raw)` | to clipboard; `raw`: the recognized text | `not_found`, `invalid_input` | | Dictations, panneau |
| `reprocess_dictation(id, mode_id) -> string` | runs a mode again, keeps nothing | `not_found`, `invalid_input`, `no_text_model` | | Dictations |
| `set_dictation_text(id, text) -> Dictation` | replaces, old text to `raw_text` | `not_found`, `invalid_input` | `Updated` | Dictations |
| `export_dictations(query, format: "txt" \| "json", path)` | all matching entries | `io` | | Dictations |

Event `DictationHistoryChanged`: `added { entry }`, `updated { entry }`,
`purged { id }`, `reset`.

Kept: `get_audio_file_path`, `retry_history_entry_transcription`,
`cancel_history_entry_transcription` (+ `TranscriptionJob`),
`update_history_limit` (default 200), `update_recording_retention_period`.
To retire: `get_history_entries`, `delete_history_entry`,
`toggle_history_entry_saved`, `HistoryUpdatePayload`, `transcribe_file`.

## Recording, pastille, carnet, detection (`recording.rs`, R)

Constants: poll 5 s, proposal 30 s, end countdown 60 s, marker flash 2.5 s,
consent reminder 8 s, silent track 20 s, announce 10 s (`ready` stays until
clicked). `CALL_APPS` and `BROWSERS`: Windows executables.

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `start_meeting(request: MeetingStart)` | `{ title, app, microphone }`; `app`: that app's sound only (process loopback), null: whole system; no microphone: saved as a transcription | `busy`, `permission_denied`, `io` | `MeetingsState`, `PastilleState` | Meetings, panneau |
| `pause_meeting_recording()` | stops writing, clock stops | `invalid_input` | `MeetingsState`, `PastilleState` | pastille, Meetings |
| `resume_meeting_recording()` | | `invalid_input` | same | pastille, Meetings |
| `add_meeting_marker() -> NotebookLine` | favorite at that point | `invalid_input` (none, or paused) | `NotebookChanged`, `PastilleState` | pastille, carnet, shortcut |
| `get_meeting_notebook() -> NotebookLine[]` | | | | carnet |
| `add_meeting_note(text) -> NotebookLine` | at Enter, pauses left out; allowed while paused | `invalid_input` | `NotebookChanged` | carnet |
| `get_pastille_state() -> PastilleState` | | | | pastille |
| `set_pastille_collapsed(collapsed)` | recording, paused, marker only | | `PastilleState` | pastille |
| `dismiss_pastille()` | puts away `ready`, `failed`, `to_transcribe` | | `PastilleState` | pastille |
| `answer_meeting_proposal(answer)` | `record`, `ignore`, `always_for_app`, `never_for_app` | `invalid_input` | `PastilleState`, `KlythiSettingsChanged` | pastille |
| `continue_meeting_recording()` | cancels the proposed end | `invalid_input` | `PastilleState` | pastille |
| `process_meeting_job(id)` | queues a `pending` job, transcription only | `not_found` | `MeetingsState` | pastille, Meetings |

Events:
- `PastilleState { shape, elapsed_secs, mic_level, others_level, notebook_open, collapsed }`,
  on each change and 4 a second while recording. `shape` (`shape` tag):
  `hidden`, `proposed { app }`, `recording`, `starting`,
  `ending { app_name, seconds_left }`, `paused`, `marker { position }`,
  `silent { track }`, `preparing { step: MeetingStep }`,
  `ready { meeting_id, title }`, `to_transcribe { job_id }`,
  `failed { message, openable }`. Precedence while recording: ending, paused,
  marker, silent, starting, recording.
- `NotebookChanged { lines: { id, position_ms, text | null }[] }`, null text is
  a marker.

`meeting.marker_shortcut` and `notebook_shortcut` are set while a meeting
records only (`add_meeting_marker`, `toggle_notebook`), and removed when it
stops however it stops, so the keys stay free for other apps otherwise.

Kept (`meetings::commands`): `get_meetings_state`, `stop_meeting_recording`,
`retry_meeting_job`, `dismiss_meeting_job`, `open_meeting_recordings_folder`,
and `MeetingsState { recording, jobs, revision }`. The contract adds
`RecordingStatus.paused` and `MeetingStep` `pending`,
`separating_voices { percent }` (already in `meetings/mod.rs`, unused).
To retire: `start_meeting_recording(title)`.

Seams (`platform/`, not commands): `mic_users()`, `foreground_app()`,
`running_apps()`, `process_name(pid)`, `style_window(window, style)`.
Windows: stubs; macOS and Linux: `unsupported`.

## Voices, titles, questions (`voices.rs`, P)

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `get_voices_status() -> VoicesStatus` | `{ enabled, tool_found, models_ready }` | | | Meetings, Transcriptions, Models |
| `separate_voices(id)` | queues separation (files: "Distinguer les voix"; meetings do it after the stop), undoable | `not_found`, `missing_tool`, `missing_model`, `busy`, `io` | `MeetingsState` (`separating_voices`) | Transcriptions |
| `list_unnamed_voices(id) -> UnnamedVoice[]` | numbered voices, most talkative first; screen shows 4 | `not_found` | | Meetings, Transcriptions ("Qui parlait ?") |
| `list_known_people() -> KnownPerson[]` | | | | "Déjà connu" menu, Models |
| `rename_known_person(from, to)` | onto an existing name: merged | `not_found`, `invalid_input` | `KnownPeopleChanged` | Models |
| `forget_known_person(name)` | | `not_found` | `KnownPeopleChanged` | Models |
| `list_summary_templates() -> SummaryTemplate[]` | `general`, `decisions`, `equipe`, `entretien`, `cours`, `perso` | | | Meetings, Settings |
| `title_meeting(id) -> string` | asks the text model, renames | `not_found`, `no_text_model`, `busy` | revision | Meetings |
| `ask_meeting(id, question) -> string` | free question on one project | `not_found`, `invalid_input`, `no_text_model`, `busy` | | Meetings, Transcriptions |
| `ask_meetings(question) -> MeetingsAnswer` | across all meetings, cited passages | `invalid_input`, `no_text_model`, `busy` | | Meetings |

Event `KnownPeopleChanged { people }`. Naming a voice and merging two voices
of a meeting stay `rename_meeting_speaker(id, from, to)` (kept); the report
stays `summarize_meeting(id, template)` and the template settings
`change_meeting_template_setting`, `change_meeting_auto_summary_setting`,
`change_meeting_notes_dir_setting` (kept). Seam:
`learn_from_project(app, project)`, called by L after every save.

## Text model (`text_model.rs`, T)

Sources: `local` (bundled `llama-server`, `127.0.0.1:11436`, start timeout
180 s, stop after 300 s idle, request timeout 300 s; it asks every request
for the key of the run, `LLAMA_API_KEY`), `ollama`, and `apple`: Apple
Intelligence (FoundationModels, macOS 26, Apple Silicon) through the Swift
bridge, 8 000 characters at once, offered on macOS only. `problem` for
`apple`: `apple_needs_newer_macos`, `apple_not_eligible`, `apple_turned_off`,
`apple_not_ready`. Catalog (as on the Mac): Gemma 4 E2B (default), Qwen3
1,7B, Gemma 4 E4B, with sizes and sha256.

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `get_text_model_status() -> TextModelStatus` | `{ source, model, problem, server }` | | | Models, Settings, Modes |
| `list_local_text_models() -> LocalTextModel[]` | catalog and disk | | | Models |
| `download_text_model(id)` | returns at once | `not_found`, `busy` | `ModelDownload` | Models |
| `cancel_text_model_download(id)` | removes the partial file | `not_found` | `ModelDownload` (`cancelled`) | Models |
| `delete_text_model(id)` | stops the server first if needed | `not_found` | | Models |
| `list_ollama_models(base_url) -> string[]` | | `invalid_input`, `network` | | Models |
| `start_text_server()` | returns once it answers | `missing_tool`, `no_text_model`, `internal` | `TextServerState` | Models |
| `stop_text_server()` | | | `TextServerState` | Models |
| `test_text_model() -> TextModelTest` | one short request, `{ answer, elapsed_ms }` | `no_text_model`, `network`, `busy` | | Models |

Events: `TextServerState` (`stopped`, `starting { model }`, `running { model }`,
`failed { message }`); `ModelDownload { family: "text" | "voice", model_id, status }`,
`status`: `downloading { downloaded_bytes, total_bytes }`, `verifying`,
`done`, `cancelled`, `failed { message }`, at most 10 a second per model.
Seam: `ask(app, instructions, text) -> string`, blocking, for D, P and L.
To retire, no screen calls them any more: `set_post_process_provider`,
`change_post_process_base_url_setting`, `change_post_process_model_setting`,
`fetch_post_process_models`, `change_post_process_api_key_setting`.

The speech recognition of macOS (SpeechAnalyzer on macOS 26,
SFSpeechRecognizer on the device before) is a transcription model of Handy's
registry: id `apple-speech`, `source: "System"`, always `is_downloaded`, no
size, never downloaded or deleted, never auto-selected. Its path
`klythi-native://apple-speech` tells the transcription worker to run the
bridge instead of transcribe.cpp. No live preview; the older recognizer
asks for the speech recognition permission at its first load.

## Voice models (`aux_models.rs`, T)

Segmentation (pyannote 3.0, `model.onnx`, 5.99 MB) and voiceprint (CAM++,
29.6 MB), in `modeles/`.

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `list_aux_models() -> AuxModel[]` | | | | Models |
| `download_aux_models()` | the missing ones | | `ModelDownload` (`voice`) | Models, "Qui parlait ?" |
| `cancel_aux_models_download()` | | | `ModelDownload` | Models |
| `delete_aux_models()` | | `busy` | | Models |

## Library and editor (`library.rs`, L)

Writes go through `MeetingManager::library()` then `touch_library()`, which
grows `MeetingsState.revision`: lists read again when it changes.

| Command | Does | Errors | Called from |
| --- | --- | --- | --- |
| `list_library(query: LibraryQuery) -> LibraryItem[]` | `search` (title, name, tags, text; case, accents, width ignored), `kind`, `tag`, `favorites_only`, `sort` (`modified`, `created`, `title`) | | Transcriptions, Meetings |
| `open_project(id) -> ProjectDetail` | opens with an undo stack | `not_found`, `busy` | Transcriptions, Meetings |
| `close_project(id)` | drops the stack | | Transcriptions, Meetings |
| `edit_project(id, op: EditOp) -> ProjectDetail` | applies, saves | `not_found`, `invalid_input`, `busy`, `io` | editor |
| `undo_project(id) -> ProjectDetail` | | `not_found`, `invalid_input` | editor (Ctrl+Z) |
| `set_project_tags(id, tags) -> string[]` | trimmed, deduped, known spelling kept | `not_found` | Transcriptions, Meetings |
| `list_library_tags() -> string[]` | | | Transcriptions, Meetings |
| `reveal_project_source(id)` | media in the file manager | `not_found`, `io` | Transcriptions, Meetings |

`EditOp` (tag `op`): `set_text { index, text }`, `merge_with_next { index }`,
`split { index, at_char }` (time pro rata of characters, speaker and favorite
copied), `set_speaker { index, speaker }`, `rename_speaker { from, to }`
(merges onto an existing name), `delete_segment { index }`,
`delete_matching { index }`, `set_favorite { index, favorite }`,
`insert_after { index }`, `set_bounds { index, start_ms, end_ms }`,
`shift_all { delta_ms }`, `replace_all { find, replace }`,
`merge_into_sentences`, `clean`.

Kept (`meetings::commands`, any project): `rename_meeting`, `delete_meeting`
(to the library's `corbeille`), `list_meetings`, `set_meeting_action_done`.
To retire: `get_meeting` and `MeetingDetail`. Seam for P:
`replace_segments(app, id, segments)`.

## Files (`files.rs`, L)

| Command | Does | Errors | Emits | Called from |
| --- | --- | --- | --- | --- |
| `queue_files(paths, as_tracks) -> FileJob[]` | one job per file, or one multi-track job | `invalid_input`, `no_transcription_model` | `FileJobsChanged` | Transcriptions (button, drag and drop) |
| `list_file_jobs() -> FileJob[]` | | | | Transcriptions |
| `cancel_file_job(id)` | waiting or running | `not_found` | `FileJobsChanged` | Transcriptions |
| `dismiss_file_job(id)` | finished ones | `not_found`, `busy` | `FileJobsChanged` | Transcriptions |

Event `FileJobsChanged { jobs: { id, names, state }[] }`, `state`: `waiting`,
`transcribing { percent }`, `done { project_id }`, `cancelled`,
`failed { message }`. Accepted: `FILE_EXTENSIONS`.

## Export (`export.rs`, L)

Formats: `txt`, `md`, `srt`, `vtt`, `docx`, `json`, `csv`, `html`, `perso`.
`ExportOptions { timestamps, end_time, milliseconds, chars_per_line, multiple_lines, template, favorites_only, with_words }`
(defaults: all false, 0, `multiple_lines` true, template `[{debut}] {texte}`).
Speakers always prefix their segments, as on the Mac.

| Command | Does | Errors | Called from |
| --- | --- | --- | --- |
| `export_project_text(id, format, options) -> string` | for copy and preview, not docx | `not_found`, `invalid_input` | editor |
| `export_project(id, format, path, options) -> string` | writes to the picked path | `not_found`, `invalid_input`, `io` | editor, auto export |
| `export_project_beside(id, format, path, options) -> string` | "write next to the media": never replaces a file (`name-2.ext`, `name-3.ext`), returns the path written | `not_found`, `invalid_input`, `io` | editor |
| `export_file_name(id, format, with_words) -> string` | save dialog default | `not_found` | editor |

To retire: `meeting_text`, `export_meeting`, `meeting_file_name`.

## Replacements file (`replacements.rs`, K1)

| Command | Does | Errors | Called from |
| --- | --- | --- | --- |
| `import_replacements(path) -> { added, ignored }` | adds the rules of a JSON or CSV file to `text_replacements` and saves; `ignored` counts duplicates and lines that are not a rule | `invalid_input` (relative path, folder, over 1 MiB, not UTF-8, bad JSON, past 200 rules: nothing changes), `io` | settings, Text |
| `export_replacements(path) -> number` | writes the list as the Mac's JSON, returns the count | `invalid_input`, `io` | settings, Text |

## macOS permissions (`permissions.rs`)

The first-launch screen (`src/app/Autorisations.tsx`) on macOS, shown at any
launch while the microphone or Accessibility is missing. Off macOS the reads
answer `supported: false` with everything `granted`, and the two others
`unsupported`; Windows keeps `get_windows_microphone_permission_status`.

| Command | Does | Errors | Called from |
| --- | --- | --- | --- |
| `get_macos_permissions() -> MacPermissions` | reads the three answers, prompts nothing | | App (startup), permissions screen (every second while shown) |
| `request_macos_permission(permission: MacPermission)` | the system prompt: microphone while `not_asked`, Accessibility while missing; otherwise opens System Settings at its pane | `unsupported`, `internal` | permissions screen |
| `open_macos_privacy_settings(permission)` | opens System Settings, Privacy & Security, at the pane | `unsupported`, `internal` | permissions screen (Accessibility, second click) |

`MacPermissions { supported, microphone, accessibility, system_audio }`, each
an `Access`: `granted`, `denied` (or restricted), `not_asked`, `unknown`.
`MacPermission`: `microphone`, `accessibility`, `system_audio` (the meeting's
"Autres" track, `NSAudioCaptureUsageDescription`, read with the TCC preflight
since there is no public call; macOS asks for it at the first recording, so
the screen offers no prompt for it, only System Settings once refused).
Accessibility has no "never asked" on macOS: missing reads `not_asked`.

## Windows (`windows.rs`)

Labels: `main`, `recording_overlay` (HUD), `pastille`, `carnet`, `panneau`.
Small windows are created hidden at startup and styled by
`platform::style_window` (no taskbar button, no focus except the carnet,
hidden from capture). The HUD lets every click through
(`set_ignore_cursor_events`), as the Mac's does: it has no button. Carnet: 380 x 460, min 300 x 220, frame kept.

| Command | Does | Errors | Called from |
| --- | --- | --- | --- |
| `open_main_window(route: MainRoute \| null)` | shows main, emits `NavigateTo` | | pastille ("Ouvrir"), panneau, carnet |
| `open_window(window: AppWindow)` | carnet while recording; HUD and pastille refused | `invalid_input` | pastille, panneau |
| `close_window(window)` | hides | `invalid_input` (pastille while recording) | carnet, panneau |
| `pastille_drag_ended() -> PastilleAnchor` | snaps, saves the anchor | | pastille |
| `quit_app()` | stops and keeps a recording, quits | | panneau |

Event `NavigateTo { route: { screen, project_id } }`, `screen`: `dictations`,
`modes`, `transcriptions`, `meetings`, `models`, `settings`.
To retire: `show_main_window_command`.

Panneau, as on the Mac: status (`HudState`, `MeetingsState`), meeting row
(`start_meeting` or `stop_meeting_recording`), mode grid (`list_modes`,
`set_active_mode`), last dictation (`list_dictations` with `limit: 1`,
`copy_dictation`), footer (`open_main_window`, `quit_app`).

## Where the Mac was ambiguous, and the choice

- Mode raw values are French on the Mac; Klythi stores English snake_case,
  and its own icon keys and English tint names.
- The Mac's HUD has no locked state and shows no tint: `locked` kept (Handy
  has toggle), tint dropped.
- The Mac's history records neither mode nor duration nor language, and is not
  paginated: added because the brief asks for them.
- The Mac's notebook cannot edit or delete a line: neither can Klythi's.
- The Mac's "Toujours" remembers a calendar series (calendar out of scope):
  Klythi remembers the app (`always_for_app`), plus `never_for_app`, as the
  brief asks. The Mac's code says "Jamais par app".
- The Mac has no trial and no download cancel: added per the brief.
- The Mac's editor has no merge of two segments (only "Fusionner en phrases"
  and "Nettoyer le texte"): `merge_with_next` added per the brief, the Mac's
  two kept.
- Several files dropped on the Mac make one multi-track project: `as_tracks`
  keeps it possible; the default of the screen is the queue, as the brief asks.
- Export: the Mac's pdf and avid are left out; its speaker prefix has no
  toggle, so Klythi has none.
- Undo on the Mac does not restore a summary rewritten by a rename: Klythi
  snapshots it too.

## For the orchestrator

- Capabilities: add `pastille`, `carnet`, `panneau` to the windows of
  `capabilities/default.json` (core events and commands); the dialog plugin's
  save and open for `main` (exports, file picker).
- Asset protocol: already on with scope `**`; narrow it to the app data folder
  and the media folders the user opens, for playback of tracks and voice
  samples.
- `windows` crate features for `platform/windows.rs` and process loopback:
  `Win32_Media_Audio` (`IAudioSessionManager2`, `IAudioSessionControl2`,
  `ActivateAudioInterfaceAsync`), `Win32_System_Com`,
  `Win32_System_ProcessStatus` if `GetModuleBaseNameW` is used. Already there:
  `Win32_UI_WindowsAndMessaging`, `Win32_System_Threading`,
  `Win32_Foundation`.
- docx: needs a zip writer. `zip` is already in `Cargo.lock` (transitive), so
  a direct dependency adds no crate; `crc32fast` is there too for a stored
  zip written by hand.
- Bundle: `llama-server` and `klythi-voix` as sidecars (`externalBin`).
- `pnpm install --frozen-lockfile` fails on pnpm 11 with
  `ERR_PNPM_IGNORED_BUILDS` (esbuild); it wrote an untracked
  `pnpm-workspace.yaml` with `allowBuilds: esbuild: set this to true or false`
  in this worktree. Decide `esbuild: true` there, per the pnpm rule.
