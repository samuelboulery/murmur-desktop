//! klythi-voix: speaker turns and voice embeddings of a WAV file, as JSON on
//! stdout. The only code of klythi that links sherpa-onnx, so its static link
//! (and static CRT on Windows) stays out of the app. The protocol is a
//! contract, see README.md. No rule lives here: merging voices, thresholds on
//! similarity and the memory of known voices belong to klythi-core.

// The Windows static libraries of sherpa-onnx are built with /MT. Linking them
// with the dynamic CRT fails late and obscurely, so fail early and clearly.
#[cfg(all(target_env = "msvc", not(target_feature = "crt-static")))]
compile_error!(
    "klythi-voix needs the static CRT on Windows: build from crates/klythi-voix \
     (its .cargo/config.toml sets it) or set RUSTFLAGS=-C target-feature=+crt-static"
);

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hound::{SampleFormat, WavReader};
use serde::{Deserialize, Serialize};
use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig,
};

/// The only audio format accepted: what the meeting recorder writes.
const SAMPLE_RATE: u32 = 16_000;

/// sherpa-onnx failed: a model would not load, or inference gave nothing.
const EXIT_ENGINE: u8 = 1;
/// The command line is wrong.
const EXIT_USAGE: u8 = 2;
/// An input is missing or refused: file, WAV format, spans.
const EXIT_INPUT: u8 = 3;

const USAGE: &str = "usage:
  klythi-voix analyse --segmentation <onnx> --embedding <onnx> [--threads 4] [--threshold 0.5] <wav>
  klythi-voix empreintes --embedding <onnx> --spans <json file, or - for stdin> [--threads 4] <wav>
  klythi-voix --version";

#[derive(Debug, PartialEq)]
struct Failure {
    code: u8,
    message: String,
}

fn usage(message: impl Into<String>) -> Failure {
    Failure {
        code: EXIT_USAGE,
        message: format!("{}\n{USAGE}", message.into()),
    }
}

fn input(message: impl Into<String>) -> Failure {
    Failure {
        code: EXIT_INPUT,
        message: message.into(),
    }
}

fn engine(message: impl Into<String>) -> Failure {
    Failure {
        code: EXIT_ENGINE,
        message: message.into(),
    }
}

#[derive(Debug, PartialEq)]
enum Command {
    Analyse {
        segmentation: String,
        embedding: String,
        threads: i32,
        threshold: f32,
        wav: PathBuf,
    },
    Empreintes {
        embedding: String,
        spans: String,
        threads: i32,
        wav: PathBuf,
    },
    Version,
}

/// Reads the command line (without the program name). Options are written
/// `--name value`; exactly one positional argument, the WAV file.
fn parse(args: &[String]) -> Result<Command, Failure> {
    let (name, rest) = args.split_first().ok_or_else(|| usage("no command"))?;
    let allowed: &[&str] = match name.as_str() {
        "--version" if rest.is_empty() => return Ok(Command::Version),
        "analyse" => &["--segmentation", "--embedding", "--threads", "--threshold"],
        "empreintes" => &["--embedding", "--spans", "--threads"],
        other => return Err(usage(format!("unknown command: {other}"))),
    };
    let mut options: HashMap<&str, &str> = HashMap::new();
    let mut positional: Vec<&str> = Vec::new();
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        if !arg.starts_with("--") {
            positional.push(arg);
            continue;
        }
        if !allowed.contains(&arg.as_str()) {
            return Err(usage(format!("unknown option for {name}: {arg}")));
        }
        let value = rest
            .next()
            .ok_or_else(|| usage(format!("{arg} needs a value")))?;
        if options.insert(arg, value).is_some() {
            return Err(usage(format!("{arg} given twice")));
        }
    }
    let [wav] = positional[..] else {
        return Err(usage(format!(
            "expected exactly one WAV file, got {}",
            positional.len()
        )));
    };
    let required = |option: &str| {
        options
            .get(option)
            .map(|value| value.to_string())
            .ok_or_else(|| usage(format!("{option} is required")))
    };
    let threads = match options.get("--threads") {
        None => 4,
        Some(value) => value
            .parse::<i32>()
            .ok()
            .filter(|threads| (1..=256).contains(threads))
            .ok_or_else(|| usage(format!("--threads must be between 1 and 256, got {value}")))?,
    };
    let wav = PathBuf::from(wav);
    if name == "empreintes" {
        return Ok(Command::Empreintes {
            embedding: required("--embedding")?,
            spans: required("--spans")?,
            threads,
            wav,
        });
    }
    let threshold = match options.get("--threshold") {
        None => 0.5,
        Some(value) => value
            .parse::<f32>()
            .ok()
            .filter(|threshold| threshold.is_finite() && *threshold > 0.0)
            .ok_or_else(|| {
                usage(format!(
                    "--threshold must be a positive number, got {value}"
                ))
            })?,
    };
    Ok(Command::Analyse {
        segmentation: required("--segmentation")?,
        embedding: required("--embedding")?,
        threads,
        threshold,
        wav,
    })
}

/// One stretch of audio, in seconds from the start of the file. Unknown keys
/// are ignored, so a turn of `analyse` is a valid span.
#[derive(Debug, Deserialize, PartialEq)]
struct Span {
    start: f64,
    end: f64,
}

#[derive(Debug, Serialize, PartialEq)]
struct Turn {
    start: f64,
    end: f64,
    speaker: i32,
}

#[derive(Debug, Serialize, PartialEq)]
struct Analysis {
    duration: f64,
    turns: Vec<Turn>,
}

#[derive(Debug, Serialize, PartialEq)]
struct Embeddings {
    dim: usize,
    vectors: Vec<Option<Vec<f32>>>,
}

/// Seconds, rounded to the millisecond.
fn millis(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

fn require_file(path: &Path, what: &str) -> Result<(), Failure> {
    if path.is_file() {
        Ok(())
    } else {
        Err(input(format!("{what} not found: {}", path.display())))
    }
}

/// Opens a WAV and refuses anything but 16 kHz mono 16-bit PCM. Nothing is
/// resampled here: the recorder already writes this format, and a silent
/// conversion would hide a caller that sends the wrong file.
fn open_wav(path: &Path) -> Result<WavReader<BufReader<File>>, Failure> {
    require_file(path, "WAV file")?;
    let reader = WavReader::open(path)
        .map_err(|error| input(format!("cannot read WAV {}: {error}", path.display())))?;
    let spec = reader.spec();
    if spec.sample_rate != SAMPLE_RATE
        || spec.channels != 1
        || spec.bits_per_sample != 16
        || spec.sample_format != SampleFormat::Int
    {
        return Err(input(format!(
            "{}: expected 16000 Hz, 1 channel, 16-bit integer PCM; found {} Hz, {} channel(s), {}-bit {}",
            path.display(),
            spec.sample_rate,
            spec.channels,
            spec.bits_per_sample,
            match spec.sample_format {
                SampleFormat::Int => "integer",
                SampleFormat::Float => "float",
            },
        )));
    }
    Ok(reader)
}

/// The next `count` samples, scaled to [-1, 1) like sherpa-onnx's own reader.
fn read_samples(
    reader: &mut WavReader<BufReader<File>>,
    count: usize,
    into: &mut Vec<f32>,
) -> Result<(), Failure> {
    for sample in reader.samples::<i16>().take(count) {
        let sample = sample.map_err(|error| input(format!("WAV data unreadable: {error}")))?;
        into.push(f32::from(sample) / 32_768.0);
    }
    Ok(())
}

fn embedding_config(model: &str, threads: i32) -> SpeakerEmbeddingExtractorConfig {
    SpeakerEmbeddingExtractorConfig {
        model: Some(model.to_string()),
        num_threads: threads,
        ..Default::default()
    }
}

fn analyse(
    segmentation: &str,
    embedding: &str,
    threads: i32,
    threshold: f32,
    wav: &Path,
) -> Result<Analysis, Failure> {
    require_file(Path::new(segmentation), "segmentation model")?;
    require_file(Path::new(embedding), "embedding model")?;
    let mut reader = open_wav(wav)?;
    let total = reader.duration() as usize;
    // sherpa-onnx takes the sample count as a 32-bit integer (37 hours).
    if i32::try_from(total).is_err() {
        return Err(input(format!("{}: too long to analyse", wav.display())));
    }
    let mut samples = Vec::with_capacity(total);
    read_samples(&mut reader, total, &mut samples)?;
    let duration = millis(samples.len() as f64 / f64::from(SAMPLE_RATE));
    if samples.is_empty() {
        return Ok(Analysis {
            duration,
            turns: Vec::new(),
        });
    }
    let config = OfflineSpeakerDiarizationConfig {
        segmentation: OfflineSpeakerSegmentationModelConfig {
            pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                model: Some(segmentation.to_string()),
                ..Default::default()
            },
            num_threads: threads,
            ..Default::default()
        },
        embedding: embedding_config(embedding, threads),
        clustering: FastClusteringConfig {
            threshold,
            ..Default::default()
        },
        ..Default::default()
    };
    let diarization = OfflineSpeakerDiarization::create(&config)
        .ok_or_else(|| engine("sherpa-onnx could not load the diarization models"))?;
    if diarization.sample_rate() != SAMPLE_RATE as i32 {
        return Err(engine(format!(
            "the segmentation model expects {} Hz audio, not {SAMPLE_RATE}",
            diarization.sample_rate()
        )));
    }
    let result = diarization
        .process(&samples)
        .ok_or_else(|| engine("sherpa-onnx returned no diarization result"))?;
    let turns = result
        .sort_by_start_time()
        .into_iter()
        .map(|segment| Turn {
            start: millis(f64::from(segment.start)),
            end: millis(f64::from(segment.end)),
            speaker: segment.speaker,
        })
        .collect();
    Ok(Analysis { duration, turns })
}

/// The units of `--spans`: a JSON array of units, each an array of spans.
fn parse_units(json: &str) -> Result<Vec<Vec<Span>>, Failure> {
    serde_json::from_str(json).map_err(|error| {
        input(format!(
            "spans: expected [[{{\"start\": seconds, \"end\": seconds}}, ...], ...]: {error}"
        ))
    })
}

/// Sample ranges of every span, checked against a file of `total` samples. As
/// in the macOS tool: a span that is empty, reversed, negative or starts past
/// the end of the audio is an error, an end past the audio is clamped.
fn sample_ranges(units: &[Vec<Span>], total: u32) -> Result<Vec<Vec<(u32, u32)>>, Failure> {
    let position = |seconds: f64| (seconds * f64::from(SAMPLE_RATE)).round();
    units
        .iter()
        .enumerate()
        .map(|(unit, spans)| {
            spans
                .iter()
                .enumerate()
                .map(|(index, span)| {
                    let (start, end) = (position(span.start), position(span.end));
                    if span.start < 0.0 || end <= start || start >= f64::from(total) {
                        return Err(input(format!(
                            "spans: unit {unit}, span {index} ({} to {} s) is empty or outside the audio ({} s)",
                            span.start,
                            span.end,
                            millis(f64::from(total) / f64::from(SAMPLE_RATE)),
                        )));
                    }
                    // Both fit in u32: 0 <= start < total, and end is clamped to total.
                    Ok((start as u32, end.min(f64::from(total)) as u32))
                })
                .collect()
        })
        .collect()
}

fn empreintes(
    embedding: &str,
    spans: &str,
    threads: i32,
    wav: &Path,
) -> Result<Embeddings, Failure> {
    require_file(Path::new(embedding), "embedding model")?;
    let json = if spans == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|error| input(format!("spans: cannot read stdin: {error}")))?;
        text
    } else {
        std::fs::read_to_string(spans)
            .map_err(|error| input(format!("spans: cannot read {spans}: {error}")))?
    };
    let units = parse_units(&json)?;
    let mut reader = open_wav(wav)?;
    let ranges = sample_ranges(&units, reader.duration())?;

    let extractor = SpeakerEmbeddingExtractor::create(&embedding_config(embedding, threads))
        .ok_or_else(|| engine("sherpa-onnx could not load the embedding model"))?;
    let dim = usize::try_from(extractor.dim())
        .map_err(|_| engine("the embedding model reports a negative dimension"))?;
    let mut vectors = Vec::with_capacity(ranges.len());
    // One unit in memory at a time: a two-hour meeting is 460 MB as floats.
    let mut samples = Vec::new();
    for (unit, spans) in ranges.iter().enumerate() {
        samples.clear();
        for &(start, end) in spans {
            reader
                .seek(start)
                .map_err(|error| input(format!("WAV data unreadable: {error}")))?;
            read_samples(&mut reader, (end - start) as usize, &mut samples)?;
        }
        let stream = extractor
            .create_stream()
            .ok_or_else(|| engine("sherpa-onnx could not create an embedding stream"))?;
        if !samples.is_empty() {
            stream.accept_waveform(SAMPLE_RATE as i32, &samples);
        }
        stream.input_finished();
        if !extractor.is_ready(&stream) {
            warn(&format!(
                "unit {unit}: too short for the model ({} samples), no vector",
                samples.len()
            ));
            vectors.push(None);
            continue;
        }
        let vector = extractor
            .compute(&stream)
            .ok_or_else(|| engine(format!("sherpa-onnx computed no embedding for unit {unit}")))?;
        if vector.iter().all(|value| value.is_finite()) {
            vectors.push(Some(vector));
        } else {
            warn(&format!(
                "unit {unit}: the embedding is not finite, no vector"
            ));
            vectors.push(None);
        }
    }
    Ok(Embeddings { dim, vectors })
}

/// A line on stderr. If stderr itself is gone there is nowhere left to say so.
fn warn(message: &str) {
    let _ = writeln!(io::stderr(), "klythi-voix: {message}");
}

fn to_json(value: &impl Serialize) -> Result<String, Failure> {
    serde_json::to_string(value)
        .map_err(|error| engine(format!("cannot encode the result: {error}")))
}

/// Runs the command and returns the whole JSON document: nothing reaches
/// stdout before the work is done, so a failure never leaves half a document.
fn run(args: &[String]) -> Result<String, Failure> {
    match parse(args)? {
        Command::Version => to_json(&serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "sherpa_onnx": sherpa_onnx::version(),
        })),
        Command::Analyse {
            segmentation,
            embedding,
            threads,
            threshold,
            wav,
        } => to_json(&analyse(
            &segmentation,
            &embedding,
            threads,
            threshold,
            &wav,
        )?),
        Command::Empreintes {
            embedding,
            spans,
            threads,
            wav,
        } => to_json(&empreintes(&embedding, &spans, threads, &wav)?),
    }
}

fn main() -> ExitCode {
    let args: Result<Vec<String>, Failure> = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|arg| usage(format!("argument is not valid Unicode: {arg:?}")))
        })
        .collect();
    let written = args.and_then(|args| run(&args)).and_then(|json| {
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{json}")
            .and_then(|()| stdout.flush())
            .map_err(|error| engine(format!("cannot write the result: {error}")))
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            warn(&failure.message);
            ExitCode::from(failure.code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    fn code(line: &str) -> u8 {
        run(&args(line)).unwrap_err().code
    }

    #[test]
    fn analyse_arguments() {
        assert_eq!(
            parse(&args(
                "analyse --segmentation s.onnx --embedding e.onnx a.wav"
            ))
            .unwrap(),
            Command::Analyse {
                segmentation: "s.onnx".into(),
                embedding: "e.onnx".into(),
                threads: 4,
                threshold: 0.5,
                wav: "a.wav".into(),
            }
        );
        assert_eq!(
            parse(&args(
                "analyse a.wav --threshold 0.7 --threads 2 --embedding e.onnx --segmentation s.onnx"
            ))
            .unwrap(),
            Command::Analyse {
                segmentation: "s.onnx".into(),
                embedding: "e.onnx".into(),
                threads: 2,
                threshold: 0.7,
                wav: "a.wav".into(),
            }
        );
    }

    #[test]
    fn empreintes_arguments() {
        assert_eq!(
            parse(&args("empreintes --embedding e.onnx --spans - a.wav")).unwrap(),
            Command::Empreintes {
                embedding: "e.onnx".into(),
                spans: "-".into(),
                threads: 4,
                wav: "a.wav".into(),
            }
        );
        assert_eq!(parse(&args("--version")).unwrap(), Command::Version);
    }

    #[test]
    fn wrong_command_lines_are_usage_errors() {
        for line in [
            "",
            "diarize a.wav",
            "analyse --embedding e.onnx a.wav",
            "analyse --segmentation s.onnx --embedding e.onnx",
            "analyse --segmentation s.onnx --embedding e.onnx a.wav b.wav",
            "analyse --segmentation s.onnx --embedding e.onnx --threads 0 a.wav",
            "analyse --segmentation s.onnx --embedding e.onnx --threshold nan a.wav",
            "analyse --segmentation s.onnx --embedding e.onnx --embedding f.onnx a.wav",
            "analyse --segmentation s.onnx --embedding e.onnx --spans - a.wav",
            "analyse --segmentation s.onnx a.wav --embedding",
            "empreintes --embedding e.onnx a.wav",
            "empreintes --embedding e.onnx --spans - --threshold 0.5 a.wav",
        ] {
            assert_eq!(code(line), EXIT_USAGE, "{line}");
        }
    }

    #[test]
    fn missing_files_are_input_errors() {
        assert_eq!(
            code(
                "analyse --segmentation /nowhere/s.onnx --embedding /nowhere/e.onnx /nowhere/a.wav"
            ),
            EXIT_INPUT
        );
        assert_eq!(
            code("empreintes --embedding /nowhere/e.onnx --spans /nowhere/s.json /nowhere/a.wav"),
            EXIT_INPUT
        );
    }

    #[test]
    fn output_shape() {
        let analysis = Analysis {
            duration: millis(52.3456),
            turns: vec![Turn {
                start: millis(f64::from(1.318_f32)),
                end: millis(f64::from(6.865_f32)),
                speaker: 1,
            }],
        };
        assert_eq!(
            to_json(&analysis).unwrap(),
            r#"{"duration":52.346,"turns":[{"start":1.318,"end":6.865,"speaker":1}]}"#
        );
        let embeddings = Embeddings {
            dim: 2,
            vectors: vec![Some(vec![0.25, -1.5]), None],
        };
        assert_eq!(
            to_json(&embeddings).unwrap(),
            r#"{"dim":2,"vectors":[[0.25,-1.5],null]}"#
        );
    }

    #[test]
    fn spans_input() {
        // A turn of `analyse` is a valid span: the extra key is ignored.
        let units = parse_units(
            r#"[[{"start":0.318,"end":3.9,"speaker":1},{"start":10,"end":12}],[],[{"start":59.5,"end":70}]]"#,
        )
        .unwrap();
        // 60 s of audio: the last span is clamped to the end of the file.
        assert_eq!(
            sample_ranges(&units, 960_000).unwrap(),
            vec![
                vec![(5_088, 62_400), (160_000, 192_000)],
                vec![],
                vec![(952_000, 960_000)]
            ]
        );
        for refused in [
            r#"[[{"start":-1,"end":2}]]"#,
            r#"[[{"start":2,"end":2}]]"#,
            r#"[[{"start":3,"end":2}]]"#,
            r#"[[{"start":60,"end":61}]]"#,
        ] {
            let units = parse_units(refused).unwrap();
            assert_eq!(
                sample_ranges(&units, 960_000).unwrap_err().code,
                EXIT_INPUT,
                "{refused}"
            );
        }
        for malformed in [
            "",
            "{}",
            r#"[{"start":0,"end":1}]"#,
            r#"[[{"start":0}]]"#,
            r#"[[["a","b"]]]"#,
        ] {
            assert_eq!(
                parse_units(malformed).unwrap_err().code,
                EXIT_INPUT,
                "{malformed}"
            );
        }
    }

    #[test]
    fn wav_format() {
        let dir = std::env::temp_dir().join(format!("klythi-voix-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, sample_rate: u32, channels: u16| {
            let path = dir.join(name);
            let spec = hound::WavSpec {
                channels,
                sample_rate,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&path, spec).unwrap();
            for sample in [0_i16, 16_384, -32_768, 8_192] {
                writer.write_sample(sample).unwrap();
            }
            writer.finalize().unwrap();
            path
        };
        let good = write("good.wav", 16_000, 1);
        let mut reader = open_wav(&good).unwrap();
        assert_eq!(reader.duration(), 4);
        reader.seek(1).unwrap();
        let mut samples = Vec::new();
        read_samples(&mut reader, 2, &mut samples).unwrap();
        assert_eq!(samples, vec![0.5, -1.0]);

        for refused in [write("rate.wav", 48_000, 1), write("stereo.wav", 16_000, 2)] {
            let failure = open_wav(&refused).err().unwrap();
            assert_eq!(failure.code, EXIT_INPUT);
            assert!(
                failure.message.contains("expected 16000 Hz"),
                "{}",
                failure.message
            );
        }
        let not_wav = dir.join("text.wav");
        std::fs::write(&not_wav, "not a wav").unwrap();
        assert_eq!(open_wav(&not_wav).err().unwrap().code, EXIT_INPUT);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
