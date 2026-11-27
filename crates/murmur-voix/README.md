# murmur-voix

Helper binary for "Who was speaking?". It is the only code of murmur that links
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), so that the static link
of sherpa-onnx and onnxruntime (and the static CRT on Windows) stays out of the
app. The app runs it as a subprocess and reads one JSON document on stdout.

It measures, it does not decide. Merging the voices the engine split, the
similarity thresholds, the minimum speech per voice, the filter for the bogus
whole-file turn and the memory of named voices are rules of the macOS app
(`Locuteurs.swift`, `Empreintes.swift`); here they belong to
`crates/murmur-core`.

This file is the contract. Change it and the code together.

## Common rules

- **Audio**: a WAV file, 16000 Hz, 1 channel, 16-bit integer PCM (plain or
  `WAVE_FORMAT_EXTENSIBLE` header). This is what
  `src-tauri/src/meetings/recorder.rs` writes. Anything else is refused with
  exit code 3: nothing is resampled or downmixed.
- **Times**: seconds from the start of the file, as JSON numbers, rounded to
  the millisecond on output. The macOS app keeps milliseconds:
  `ms = round(seconds * 1000)`.
- **Options** are written `--name value` (not `--name=value`), in any order,
  each at most once. The WAV file is the only positional argument.
- **Models** are ONNX files given by path. Paths must be valid Unicode.
- **stdout**: on success, exactly one line, one JSON document, written once
  the work is done. On failure, stdout is empty.
- **stderr**: free text, for a log. sherpa-onnx writes its own messages there
  too. On failure, murmur-voix writes one line starting with `murmur-voix: `
  that says why, after anything sherpa-onnx wrote; a usage error (code 2)
  follows it with the usage text. Warnings use the same prefix and do not
  change the exit code.

## Exit codes

| Code  | Meaning                                                                                                                             |
| ----- | ----------------------------------------------------------------------------------------------------------------------------------- |
| 0     | Success, the JSON document is on stdout.                                                                                            |
| 1     | Engine failure: sherpa-onnx could not load a model (corrupt or wrong file), returned no result, or stdout could not be written.     |
| 2     | Usage: unknown command or option, missing or repeated option, bad `--threads` or `--threshold`, not exactly one WAV file.           |
| 3     | Input refused: a file is missing or unreadable, the WAV is not in the accepted format, the spans JSON is malformed or out of range. |
| other | The process died (panic, crash inside the native library, killed). Treat it as code 1.                                              |

Read stdout only when the exit code is 0.

## `analyse`: speaker turns

```
murmur-voix analyse --segmentation <onnx> --embedding <onnx> [--threads 4] [--threshold 0.5] <wav>
```

| Option           | Default  | Meaning                                                                                                                       |
| ---------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `--segmentation` | required | pyannote segmentation 3.0 model (`model.onnx`).                                                                               |
| `--embedding`    | required | Speaker embedding model (`3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx`).                                                |
| `--threads`      | 4        | Threads for each of the two models, 1 to 256.                                                                                 |
| `--threshold`    | 0.5      | Clustering threshold of sherpa-onnx, a positive number. Lower gives more voices (one voice split in two), higher gives fewer. |

The defaults are the values the macOS app passes. Everything else is
sherpa-onnx's default (`min_duration_on` 0.3 s, `min_duration_off` 0.5 s,
automatic number of voices).

Output:

```json
{
  "duration": 57.936,
  "turns": [
    { "start": 0.031, "end": 8.873, "speaker": 0 },
    { "start": 8.873, "end": 16.754, "speaker": 1 }
  ]
}
```

- `duration`: length of the audio, in seconds.
- `turns`: sorted by `start`. `start` and `end` in seconds, `speaker` an
  integer from 0, the voice number the engine's clustering gave. Numbers mean
  nothing across files or across two runs with different options.
- Turns are raw. They may overlap, the engine may split one person into many
  voices on a long meeting, and it can return one turn that spans the whole
  file: all of that is for the caller to handle.
- Nobody speaks (or an empty file): `"turns":[]`, exit code 0.

The whole file is held in memory as 32-bit floats (230 MB per hour).

## `empreintes`: voice embeddings of spans

```
murmur-voix empreintes --embedding <onnx> --spans <file or -> [--threads 4] <wav>
```

| Option        | Default  | Meaning                                                  |
| ------------- | -------- | -------------------------------------------------------- |
| `--embedding` | required | Speaker embedding model, the same file as for `analyse`. |
| `--spans`     | required | Path of a JSON file, or `-` to read the JSON from stdin. |
| `--threads`   | 4        | Threads for the model, 1 to 256.                         |

Input, a JSON array of units, each unit an array of spans:

```json
[
  [
    { "start": 0.031, "end": 8.873 },
    { "start": 16.872, "end": 22.981 }
  ],
  [{ "start": 8.873, "end": 16.754 }]
]
```

- A **unit** is what gets one embedding: the audio of its spans, put end to
  end in the order given. One span per unit gives one vector per span; all the
  spans of one voice in one unit give one vector for the voice (what the macOS
  tool does).
- A **span** is `{"start": seconds, "end": seconds}`. Other keys are ignored,
  so a turn of `analyse` can be passed as is. The pair `[start, end]` is also
  read.
- A span that is negative, empty, reversed, or that starts at or after the end
  of the audio is an error (exit code 3) and nothing is computed. An `end`
  past the end of the audio is clamped.

Output:

```json
{ "dim": 512, "vectors": [[-1.2385408, -0.23778129], null] }
```

- `vectors` has one entry per unit, in the order of the input.
- An entry is an array of `dim` numbers (32-bit floats), or `null` when the
  unit has too little audio for the model to produce anything (an empty unit
  for instance) or when the result is not finite. Each `null` has a warning on
  stderr.
- Vectors are not normalized (norms around 20 to 30 with this model). Compare
  them with the cosine similarity. Vectors of two different models do not
  compare.
- A vector is not a promise of quality. The model returns one for 50 ms of
  audio, and for pure silence. The caller chooses which spans are worth
  embedding and how long a unit must be (the macOS app asks for 3 s).

Only the spans are read from the file, one unit in memory at a time. The model
is loaded once per call: batch the units.

## `--version`

```
murmur-voix --version
```

prints `{"sherpa_onnx":"2.0.3","version":"0.1.0"}`. It needs no model, which
makes it the check that the binary is there and runs.

## From the macOS app to this tool

| macOS app                                                                                                                             | Here                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `Locuteurs.tours`: `locuteurs --clustering.cluster-threshold=0.5 --*.num-threads=4`, lines `start -- end speaker_NN` parsed by `lire` | `analyse --threads 4 --threshold 0.5`, `turns`                                                       |
| `Empreintes.calculer`: `empreinte <model> <wav> 4`, stdin `voice start_ms end_ms`, one line of floats per voice                       | `empreintes --threads 4`, one unit per voice                                                         |
| `Empreintes.deExtrait`: one excerpt, 2 threads                                                                                        | `empreintes --threads 2` with one unit of one span over the excerpt's WAV                            |
| Conversion to 16 kHz mono WAV, `simplifier` for extensible headers                                                                    | Not needed: the recorder writes the format, extensible headers are read. Other files: convert first. |
| `sains`, `fusionner`, `plages`, `rangs`, `noms`, `decouper`, `similarite`, `rapprocher`, the voice store                              | `crates/murmur-core`                                                                                 |

## Building

```
cd crates/murmur-voix
cargo build --release      # target/release/murmur-voix
cargo test                 # no model needed
```

Build from this folder: `.cargo/config.toml` only applies here.

The crate `sherpa-onnx` is pinned to `=2.0.3`. The build script of
`sherpa-onnx-sys` needs the prebuilt native libraries of that exact version,
found in this order:

1. `SHERPA_ONNX_LIB_DIR`: a folder of already extracted libraries.
2. `SHERPA_ONNX_ARCHIVE_DIR`: a folder that holds the archive below. It is
   copied and extracted under `target/sherpa-onnx-prebuilt/`.
3. Otherwise it downloads the archive from
   `https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/` at build
   time, without checking any hash.

Prefer 2: download once, check the SHA-256, build offline.

| Target                    | Archive                                                      | Bytes       | SHA-256                                                            |
| ------------------------- | ------------------------------------------------------------ | ----------- | ------------------------------------------------------------------ |
| `aarch64-apple-darwin`    | `sherpa-onnx-v2.0.3-osx-arm64-static-lib.tar.bz2`            | 22 092 534  | `c86468ad8f79b679550f0865cc1a67747f58b8cc8780623ed7d8367fd4b541a3` |
| `aarch64-pc-windows-msvc` | `sherpa-onnx-v2.0.3-win-arm64-static-MT-Release-lib.tar.bz2` | 151 255 089 | `5496543fcb89da9cfadb7115669d55677adc35e5e823e0858de2af826e74768c` |
| `x86_64-pc-windows-msvc`  | `sherpa-onnx-v2.0.3-win-x64-static-MT-Release-lib.tar.bz2`   | 127 590 743 | `2dfaeacf899e8d21584caab54a55933b481b5dccbb3615e92daecc6f0618e781` |

(Hashes as published by the GitHub release on 2026-11-27. The macOS, ARM64 and
x64 archives were downloaded and checked.)

### Windows

The Windows static libraries are built with `/MT`. `.cargo/config.toml` makes
Rust link the static CRT as well (`-C target-feature=+crt-static`), and
`src/main.rs` refuses to compile without it, so the binary carries one CRT and
needs no Visual C++ runtime DLL. If `RUSTFLAGS` is set in the environment it
replaces the file's flags: add `-C target-feature=+crt-static` to it.

The build script's own dependencies compile C code for the host (`ring`,
`bzip2-sys`, `zstd-sys`): the MSVC build tools are needed, and Clang for `ring`
on ARM64, as for the app itself.

Windows ARM64, in the VM of `scripts/vm/README.md` (its `env.cmd` already
sets MSVC, Clang and `CC=clang-cl`, and no `RUSTFLAGS`):

```
rem The archive, downloaded on the Mac and checked against the table above:
rem C:\m\voix-archive\sherpa-onnx-v2.0.3-win-arm64-static-MT-Release-lib.tar.bz2
call C:\murmur-test\env.cmd
cd /d C:\m\crates\murmur-voix
set SHERPA_ONNX_ARCHIVE_DIR=C:\m\voix-archive
cargo build --release --locked
cargo test --locked
dumpbin /dependents target\release\murmur-voix.exe
target\release\murmur-voix.exe --version
```

`dumpbin` must list system DLLs only: no `VCRUNTIME140.dll`, `MSVCP140.dll`
or `onnxruntime.dll`. Copy the crate without its `target/`. Cargo still needs
crates.io during the build, unless the crates are vendored.

**Windows ARM64 does not link yet (checked 2026-11-27).** The archive and
models matched their SHA-256 in the table. With MSVC Build Tools 14.44.35207
(`cargo build --release --locked` from `scripts/vm/voix-user.cmd`) everything
compiles, then `link.exe` fails with LNK2019 on 24 unresolved symbols
`__std_find_trivial_1`, `__std_search_1`, `__std_max_element_f_`,
`__std_replace_1`, `__std_rotate`, `__std_unique_4`... These are the vectorized
STL helpers that the prebuilt sherpa-onnx objects call. The ARM64 archive was
built with a newer STL than 14.44: its `libcpmt.lib` holds an almost empty
ARM64 `vector_algorithms.obj` (1 KB) and the real code only for ARM64EC. Linking
`libcpmt` explicitly, whole-archive, and `/alternatename` to the `#__std_*`
names changed nothing. Not tried: the MSVC 14.50 toolset (an opt-in component
of VS 2022 17.14), which would probably fix it but changes the default toolset
of the VM, so it needs a decision; or providing the 24 functions ourselves.

**Windows x64 works** (`x86_64-pc-windows-msvc`, built in the same VM with
`scripts/vm/voix-x64-user.cmd`, run emulated). Binary 18.9 MB, imports only
system DLLs (`KERNEL32`, `ntdll`, `ADVAPI32`, `bcryptprimitives`, `dbghelp`,
`SETUPAPI`, `dxgi`, `api-ms-win-core-*`): no VC runtime and no onnxruntime DLL.
`--version` prints `{"sherpa_onnx":"2.0.3","version":"0.1.0"}`. On the 49.6 s
dialogue: `analyse` gives the same 8 turns, same speakers and the same
boundaries to the millisecond as the Mac; `empreintes` gives vectors with
cosine 1.0000 to the Mac's. 12.9 s for `analyse` (27 s on the first, cold run)
and 2.5 s for `empreintes`, emulated on 4 cores, so slower than native.

**Accented path works**: models, WAV and spans in a folder named
`voix é à`, under the ANSI code page 1252 of the VM, give byte-identical
output (exit code 0). Not tried: characters outside the user's code page
(Cyrillic, Greek or Turkish letters under a French locale).

## Models

| File                                                | Bytes      | SHA-256                                                            |
| --------------------------------------------------- | ---------- | ------------------------------------------------------------------ |
| `model.onnx` (pyannote segmentation 3.0)            | 5 992 913  | `220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079` |
| `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx` | 29 596 979 | `98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5` |

From `huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0` and
`huggingface.co/csukuangfj/speaker-embedding-models`, the same files as the
macOS app.

## Measured (macOS arm64, 2026-11-27)

A 49.6 s dialogue of two synthetic French voices (`say -o`, Thomas and
Amélie), eight alternating turns: `analyse` returns 8 turns and 2 voices in
5.6 s, each boundary within 0.26 s of the real one. One embedding per turn
(512 numbers) in 0.9 s: cosine 0.89 to 0.96 between turns of the same voice,
0.33 to 0.38 between the two voices.
