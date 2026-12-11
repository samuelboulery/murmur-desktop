<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="">
</p>

<h1 align="center">murmur</h1>

<p align="center">
  Dictation and meeting notes, on your computer.<br>
  Windows and macOS. No account, no telemetry, nothing is sent.
</p>

<p align="center">
  <a href="LICENSE">MIT license</a> ·
  <a href="docs/confidentialite.md#murmur-privacy-policy">Privacy</a> ·
  <a href="BUILD.md">Build</a> ·
  <a href="README.md">Français</a>
</p>

---

Hold a shortcut, speak, release: the text is typed into the app you are using.
In a meeting, the app records your microphone and the call's audio, transcribes,
tells the voices apart and writes the summary. Speech recognition and the text
model run on the device, offline too once the models are downloaded.

Version 1.0.0, coming soon to the Microsoft Store. The interface is in French
and English; the developer documentation is in French.

## What it does

**Dictation.** Ctrl+Space on Windows, Option+Space on macOS (configurable).
The history keeps each dictation with the name of the app it was typed into.

**Modes.** A mode decides what happens to the dictation before it is pasted:
raw text, cleaned-up text (punctuation restored, hesitations removed), a
structured note, or an instruction applied to the selected text ("shorter",
"in English"). Each mode can have its own shortcut and switch on by itself
when a given app is in front.

**Meetings.** Two tracks are recorded, yours and everyone else's. The app can
offer to record as soon as a video call app takes the microphone. When you
stop, it transcribes, separates the speakers and remembers the voices you name
so it recognizes them next time. The summary, the action items and the answers
to questions ("what did we decide about the budget?", asked of one meeting or
all of them) come from the local text model.

**Transcriptions.** Drop an audio or video file, or one file per speaker to be
merged in time order. An editor fixes the text, the names and the timestamps.
Export to txt, Markdown, srt, vtt, csv, html, json, Word, or a line template of
your own.

## Models

The installer ships no model: each one is downloaded once, from the Models
section, and stays on the computer.

| Use                                | Available models                                                             |
| ---------------------------------- | ---------------------------------------------------------------------------- |
| Transcription                      | Parakeet, Whisper, Moonshine, Canary                                         |
| Text (modes, summaries, questions) | Gemma 4 E2B and E4B, Qwen3 1.7B, through a bundled `llama-server`; or Ollama |
| Meeting voices                     | pyannote 3.0 (segmentation), CAM++ (voiceprints), 36 MB                      |

Expect several hundred MB depending on your choices.

## Privacy

Audio, transcripts, summaries and voiceprints stay in the app's data folder.
The network is used for two things only: downloading a model when you ask
(`huggingface.co`, `blob.handy.computer`), and reaching an Ollama server if you
point it at another machine. The technical log holds no dictated text and no
meeting title.

Voiceprints are biometric data: "Forget", in Models, deletes them. Tell the
participants before you record a meeting. Details in
[docs/confidentialite.md](docs/confidentialite.md#murmur-privacy-policy).

## Requirements

- **Windows 10 or 11**, x64 or ARM64. On ARM64, speaker separation runs under
  x64 emulation.
- **macOS 10.15 or later**, Apple Silicon. Recording other apps' audio needs
  macOS 14.6. Grant microphone, accessibility (to paste the text) and system
  audio recording.

The macOS version has not been tried on a real Mac yet: feedback is welcome.

## Building from source

Stable Rust, Node 24 and pnpm (never npm or yarn).

```bash
pnpm install --frozen-lockfile
pnpm tauri dev
```

The helper binaries (`llama-server`, `murmur-voix`) are staged before building
an installer. Per-OS prerequisites, NSIS and dmg installers, and the Store's
MSIX package are covered in [BUILD.md](BUILD.md).

## Contributing

Start with [AGENTS.md](AGENTS.md): repository rules, layout, and the checks to
run before a commit. Commits use conventional prefixes (`feat:`, `fix:`,
`docs:`...) and are written in French.

```
crates/murmur-core   pure logic: library, voices, modes, export
crates/murmur-voix   helper binary for speaker separation (sherpa-onnx)
src-tauri            commands, platform, windows, text model
src                  React and TypeScript interface
```

## Credits and license

This project is a fork of [Handy](https://github.com/cjpais/Handy) by CJ Pais,
from which it takes dictation, model management and global shortcuts. It is
released under the same [MIT license](LICENSE).

It builds on [Tauri](https://tauri.app),
[llama.cpp](https://github.com/ggml-org/llama.cpp) and
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), among others.
