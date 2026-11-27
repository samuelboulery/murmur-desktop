//! murmur: "Qui parlait ?" in the processing of a recording. Runs the
//! `murmur-voix` helper (its contract: `crates/murmur-voix/README.md`) and
//! chains the rules of `murmur_core::voices` and `murmur_core::voiceprints`
//! in the order of the Mac: `tours` and `reunir` (Locuteurs.swift), then
//! `nommer` (Empreintes.swift).
//!
//! The "Moi" track is one person: nothing here is ever called on it.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};

use chrono::Utc;
use log::{info, warn};
use murmur_core::voiceprints::{self, Store, VoiceprintError};
use murmur_core::voices::{self, Embedding, Span, ToolTurn, Turn};
use murmur_core::Project;
use serde::Deserialize;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::recorder::{ME, OTHERS};
use crate::api::{ApiError, ApiErrorCode};

/// Points at a helper outside the bundle: development and tests.
pub const TOOL_ENV: &str = "MURMUR_VOIX_BIN";
/// Clustering threshold and threads the Mac passes (`seuil`, `fils`,
/// Locuteurs.swift).
const THRESHOLD: &str = "0.5";
const THREADS: &str = "4";
/// Length of a CAM++ vector (`crates/murmur-voix/README.md`).
pub const EMBEDDING_DIM: usize = 512;
/// Characters of the helper's stderr kept in an error (`suffix(300)`,
/// Locuteurs.swift).
const STDERR_TAIL: usize = 300;
/// The helper rounds its times to the millisecond.
const DURATION_SLACK: f64 = 0.01;
const RATE: usize = 16_000;

/// Why voices could not be told apart.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceError {
    MissingTool,
    MissingModel,
    /// The helper exited with a code other than 0 (`None`: it was killed).
    Failed {
        code: Option<i32>,
        stderr: String,
    },
    /// Its answer is not the documented one.
    Invalid(String),
    Io(String),
    /// A separation asked for found a single voice (`distinguerVoix`,
    /// VueFichiers.swift).
    OneVoice,
}

impl std::fmt::Display for VoiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingTool => write!(f, "murmur-voix is not in this copy of murmur"),
            Self::MissingModel => write!(f, "the voice models are not downloaded"),
            Self::Failed {
                code: Some(code),
                stderr,
            } => write!(f, "murmur-voix failed (code {code}): {stderr}"),
            Self::Failed { code: None, stderr } => {
                write!(f, "murmur-voix was stopped: {stderr}")
            }
            Self::Invalid(why) => write!(f, "murmur-voix gave an invalid answer: {why}"),
            Self::Io(why) => write!(f, "{why}"),
            Self::OneVoice => write!(f, "a single voice in this audio: nothing to tell apart"),
        }
    }
}

impl std::error::Error for VoiceError {}

impl From<VoiceError> for ApiError {
    fn from(e: VoiceError) -> Self {
        let code = match e {
            VoiceError::MissingTool => ApiErrorCode::MissingTool,
            VoiceError::MissingModel => ApiErrorCode::MissingModel,
            VoiceError::Io(_) => ApiErrorCode::Io,
            _ => ApiErrorCode::Internal,
        };
        ApiError::new(code, e.to_string())
    }
}

fn io(what: &str, e: impl std::fmt::Display) -> VoiceError {
    VoiceError::Io(format!("{what}: {e}"))
}

/* ---------- the helper ---------- */

/// What `analyse` gives, checked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Analysis {
    pub duration: f64,
    pub turns: Vec<ToolTurn>,
}

/// The two commands of `murmur-voix`. Tests put a closure-backed fake here.
pub trait VoiceTool {
    fn analyse(&self, wav: &Path) -> Result<Analysis, VoiceError>;
    /// One vector per unit, `None` where the helper had too little audio.
    fn embeddings(
        &self,
        wav: &Path,
        units: &[Vec<Span>],
    ) -> Result<Vec<Option<Embedding>>, VoiceError>;
}

/// The bundled helper and the two models it reads.
pub struct Helper {
    exe: PathBuf,
    segmentation: PathBuf,
    embedding: PathBuf,
}

fn executable_name() -> String {
    if cfg!(windows) {
        format!("{}.exe", crate::api::voices::VOICE_TOOL)
    } else {
        crate::api::voices::VOICE_TOOL.to_string()
    }
}

/// `MURMUR_VOIX_BIN` when set, otherwise the bundled one; a path that is not
/// a file is no helper.
fn pick_tool(env: Option<OsString>, bundled: Option<PathBuf>) -> Option<PathBuf> {
    match env.filter(|value| !value.is_empty()) {
        Some(value) => Some(PathBuf::from(value)),
        None => bundled,
    }
    .filter(|path| path.is_file())
}

/// Where `murmur-voix` is: `MURMUR_VOIX_BIN`, then
/// `resources/voix/murmur-voix` in the app's resources (`Locuteurs.helper`
/// and its `MURMUR_LOCUTEURS`, Locuteurs.swift).
pub fn find_tool(app: &AppHandle) -> Option<PathBuf> {
    let bundled = app
        .path()
        .resolve(
            format!("resources/voix/{}", executable_name()),
            tauri::path::BaseDirectory::Resource,
        )
        .ok();
    pick_tool(std::env::var_os(TOOL_ENV), bundled)
}

/// The segmentation and embedding models, in that order, when both are
/// downloaded whole.
pub fn find_models(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    let dir = crate::api::text_model::models_dir(app).ok()?;
    let [segmentation, embedding] = &murmur_core::text_models::VOICE_MODELS;
    let ready = crate::api::text_model::engine::download::installed(segmentation, &dir)
        && crate::api::text_model::engine::download::installed(embedding, &dir);
    ready.then(|| (dir.join(segmentation.id), dir.join(embedding.id)))
}

impl Helper {
    /// The helper and its models (`Locuteurs.indisponibilite`).
    pub fn find(app: &AppHandle) -> Result<Self, VoiceError> {
        let exe = find_tool(app).ok_or(VoiceError::MissingTool)?;
        let (segmentation, embedding) = find_models(app).ok_or(VoiceError::MissingModel)?;
        Ok(Self {
            exe,
            segmentation,
            embedding,
        })
    }

    /// Runs the helper; its stdout when it exits with 0.
    fn run(
        &self,
        args: &[&OsStr],
        input: Option<&[u8]>,
        wav: &Path,
    ) -> Result<Vec<u8>, VoiceError> {
        run_tool(&self.exe, args, input, wav)
    }
}

/// Runs `exe` without a console window, feeds `input` on stdin, and reads
/// stdout only on a zero exit (README, "Exit codes").
fn run_tool(
    exe: &Path,
    args: &[&OsStr],
    input: Option<&[u8]>,
    wav: &Path,
) -> Result<Vec<u8>, VoiceError> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // As `llama-server` (`text_model::server`): no console flashes up.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|e| io("murmur-voix could not start", e))?;
    // Fed from a thread: the helper may write to stderr before it has read
    // everything, and both pipes would then wait on each other.
    let feeder = match (input, child.stdin.take()) {
        (Some(input), Some(mut stdin)) => {
            let input = input.to_vec();
            Some(std::thread::spawn(move || stdin.write_all(&input)))
        }
        _ => None,
    };
    let output = child
        .wait_with_output()
        .map_err(|e| io("murmur-voix could not be read", e))?;
    let fed = feeder.map(|feeder| feeder.join());
    if output.status.success() {
        match fed {
            Some(Ok(Err(e))) => return Err(io("murmur-voix could not be fed", e)),
            Some(Err(_)) => return Err(VoiceError::Io("murmur-voix could not be fed".into())),
            _ => {}
        }
        return Ok(output.stdout);
    }
    Err(VoiceError::Failed {
        code: output.status.code(),
        stderr: stderr_tail(&output.stderr, wav),
    })
}

/// The end of the helper's stderr, without the audio's path: a file's name
/// can be a meeting's name, which stays out of the log.
fn stderr_tail(stderr: &[u8], wav: &Path) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.replace(&*wav.to_string_lossy(), "<audio>");
    let text = text.trim();
    let skip = text.chars().count().saturating_sub(STDERR_TAIL);
    text.chars().skip(skip).collect()
}

/// `analyse`'s document, refused when a turn falls outside the audio.
fn parse_analysis(stdout: &[u8]) -> Result<Analysis, VoiceError> {
    let analysis: Analysis =
        serde_json::from_slice(stdout).map_err(|e| VoiceError::Invalid(format!("analyse: {e}")))?;
    if !analysis.duration.is_finite() || analysis.duration < 0.0 {
        return Err(VoiceError::Invalid(format!(
            "analyse: duration {}",
            analysis.duration
        )));
    }
    let limit = analysis.duration + DURATION_SLACK;
    for turn in &analysis.turns {
        let inside = turn.start.is_finite()
            && turn.end.is_finite()
            && turn.start >= 0.0
            && turn.start < turn.end
            && turn.end <= limit;
        if !inside || turn.speaker < 0 {
            return Err(VoiceError::Invalid(format!(
                "analyse: turn {:.3}..{:.3} of voice {} in {:.3} s of audio",
                turn.start, turn.end, turn.speaker, analysis.duration
            )));
        }
    }
    Ok(analysis)
}

#[derive(Deserialize)]
struct Vectors {
    dim: usize,
    vectors: Vec<Option<Vec<f32>>>,
}

/// `empreintes`' document: one entry per unit, each of `EMBEDDING_DIM`
/// finite numbers or null.
fn parse_embeddings(stdout: &[u8], units: usize) -> Result<Vec<Option<Embedding>>, VoiceError> {
    let read: Vectors = serde_json::from_slice(stdout)
        .map_err(|e| VoiceError::Invalid(format!("empreintes: {e}")))?;
    if read.dim != EMBEDDING_DIM {
        return Err(VoiceError::Invalid(format!(
            "empreintes: vectors of {} numbers, {EMBEDDING_DIM} expected",
            read.dim
        )));
    }
    if read.vectors.len() != units {
        return Err(VoiceError::Invalid(format!(
            "empreintes: {} vectors for {units} units",
            read.vectors.len()
        )));
    }
    for vector in read.vectors.iter().flatten() {
        if vector.len() != EMBEDDING_DIM || !vector.iter().all(|x| x.is_finite()) {
            return Err(VoiceError::Invalid(format!(
                "empreintes: a vector of {} numbers, {EMBEDDING_DIM} finite expected",
                vector.len()
            )));
        }
    }
    Ok(read.vectors)
}

/// The units as `empreintes` reads them: seconds, to the millisecond.
fn spans_json(units: &[Vec<Span>]) -> String {
    let units: Vec<Vec<serde_json::Value>> = units
        .iter()
        .map(|spans| {
            spans
                .iter()
                .map(|s| {
                    serde_json::json!({
                        "start": s.start as f64 / 1000.0,
                        "end": s.end as f64 / 1000.0,
                    })
                })
                .collect()
        })
        .collect();
    serde_json::Value::from(units).to_string()
}

impl VoiceTool for Helper {
    fn analyse(&self, wav: &Path) -> Result<Analysis, VoiceError> {
        let args: [&OsStr; 10] = [
            "analyse".as_ref(),
            "--segmentation".as_ref(),
            self.segmentation.as_os_str(),
            "--embedding".as_ref(),
            self.embedding.as_os_str(),
            "--threads".as_ref(),
            THREADS.as_ref(),
            "--threshold".as_ref(),
            THRESHOLD.as_ref(),
            wav.as_os_str(),
        ];
        parse_analysis(&self.run(&args, None, wav)?)
    }

    fn embeddings(
        &self,
        wav: &Path,
        units: &[Vec<Span>],
    ) -> Result<Vec<Option<Embedding>>, VoiceError> {
        let args: [&OsStr; 8] = [
            "empreintes".as_ref(),
            "--embedding".as_ref(),
            self.embedding.as_os_str(),
            "--spans".as_ref(),
            "-".as_ref(),
            "--threads".as_ref(),
            THREADS.as_ref(),
            wav.as_os_str(),
        ];
        let input = spans_json(units);
        parse_embeddings(&self.run(&args, Some(input.as_bytes()), wav)?, units.len())
    }
}

/* ---------- the audio the helper reads ---------- */

/// A WAV in the helper's one format (16 kHz, mono, 16-bit PCM). A converted
/// copy is a temporary file, removed when this is dropped, error or not.
pub struct ToolWav {
    path: PathBuf,
    temporary: bool,
}

impl ToolWav {
    /// `source` itself when it is in the format (the recorder writes it),
    /// else a converted copy in the temporary folder.
    pub fn prepare(source: &Path) -> Result<Self, VoiceError> {
        let ready = hound::WavReader::open(source).is_ok_and(|reader| {
            let spec = reader.spec();
            spec.sample_rate == RATE as u32
                && spec.channels == 1
                && spec.bits_per_sample == 16
                && spec.sample_format == hound::SampleFormat::Int
        });
        if ready {
            return Ok(Self {
                path: source.to_path_buf(),
                temporary: false,
            });
        }
        let samples = crate::audio_toolkit::decode_audio_file(source)
            .map_err(|e| io("the audio could not be read", format!("{e:#}")))?;
        let wav = Self {
            path: std::env::temp_dir().join(format!("murmur-voix-{}.wav", Uuid::new_v4())),
            temporary: true,
        };
        crate::audio_toolkit::save_wav_file(&wav.path, &samples)
            .map_err(|e| io("the audio could not be converted", format!("{e:#}")))?;
        Ok(wav)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ToolWav {
    fn drop(&mut self) {
        if !self.temporary {
            return;
        }
        if let Err(e) = std::fs::remove_file(&self.path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                warn!("A temporary WAV of the voices was not removed: {e}");
            }
        }
    }
}

/* ---------- the memory of voices ---------- */

/// One writer of `voix.empreintes` at a time: the worker, the editor and
/// the Models screen all change it.
fn store_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// `voix.empreintes` in the library's folder, as on the Mac
/// (`Empreintes.fichier`).
pub fn memory_path(app: &AppHandle) -> Result<PathBuf, ApiError> {
    let data = crate::portable::app_data_dir(app)
        .map_err(|e| ApiError::new(ApiErrorCode::Io, format!("app data folder: {e}")))?;
    Ok(data
        .join(crate::api::LIBRARY_DIR)
        .join(voiceprints::FILE_NAME))
}

/// Applies `change` to the memory in `path` and writes it if it changed
/// (`Empreintes.modifier`).
pub fn with_store<T>(
    path: &Path,
    change: impl FnOnce(&mut Store) -> T,
) -> Result<T, VoiceprintError> {
    let _held = store_lock();
    let mut out = None;
    voiceprints::modify(path, voiceprints::MODEL, |store| out = Some(change(store)))?;
    // `modify` always runs the change.
    out.ok_or_else(|| {
        VoiceprintError::Encode(<serde_json::Error as serde::de::Error>::custom(
            "the memory was not read",
        ))
    })
}

/// The memory as it is on disk, for reading.
pub fn read_store(path: &Path) -> Result<Store, VoiceprintError> {
    let _held = store_lock();
    Store::load(path, voiceprints::MODEL)
}

/* ---------- the chain ---------- */

/// What a separation needs besides the audio.
pub struct VoicePass<'a> {
    pub tool: &'a dyn VoiceTool,
    /// `voix.empreintes`; `None` when `MeetingSettings::recognize_voices`
    /// is off (`Empreintes.actif`).
    pub memory: Option<PathBuf>,
    /// The project the voices are noted for.
    pub project: Uuid,
    /// The name of a lone voice (`seule`).
    pub alone: Option<String>,
    /// The only guest of the meeting (`invite`).
    pub guest: Option<String>,
}

impl VoicePass<'_> {
    /// The turns of the audio, the voices the helper split joined again
    /// (`Locuteurs.tours`). When the vectors for the joining fail, the
    /// helper's voices stay as they are (`reunir`).
    pub fn turns(&self, wav: &Path, progress: &dyn Fn(u8)) -> Result<Vec<Turn>, VoiceError> {
        progress(0);
        let analysis = self.tool.analyse(wav)?;
        let read = voices::turns_from_tool(&analysis.turns);
        let sound = voices::sound_turns(&read);
        if sound.len() < read.len() {
            info!(
                "Voices: {} turn(s) dropped, they covered dozens of others",
                read.len() - sound.len()
            );
        }
        progress(50);
        let ranges = voices::embedding_ranges(&sound);
        let merged = if count(&sound) > 1 && !ranges.is_empty() {
            match self.vectors(wav, &ranges) {
                Ok(vectors) => voices::merge_voices(&sound, &vectors),
                Err(e) => {
                    warn!("Voices not joined: {e}");
                    sound.clone()
                }
            }
        } else {
            sound.clone()
        };
        progress(100);
        info!(
            "Voices: {} turns, {} voices of the helper, {} after joining",
            sound.len(),
            count(&sound),
            count(&merged)
        );
        Ok(merged)
    }

    /// One vector per voice of `ranges`; a voice the helper gave none is
    /// left out (`Empreintes.calculer`).
    fn vectors(
        &self,
        wav: &Path,
        ranges: &BTreeMap<i64, Vec<Span>>,
    ) -> Result<BTreeMap<i64, Embedding>, VoiceError> {
        let units: Vec<Vec<Span>> = ranges.values().cloned().collect();
        let vectors = self.tool.embeddings(wav, &units)?;
        Ok(ranges
            .keys()
            .zip(vectors)
            .filter_map(|(&voice, vector)| Some((voice, vector?)))
            .collect())
    }

    /// The voice name of each segment (`Locuteurs.noms`), where a voice
    /// heard in another transcription takes its person's name back
    /// (`Empreintes.nommer`). The second value says why no voice could be
    /// recognized: the names then keep their numbers.
    pub fn name(
        &self,
        wav: &Path,
        segments: &[Span],
        turns: &[Turn],
    ) -> (Vec<Option<String>>, Option<String>) {
        let names = voices::names(segments, turns, self.alone.as_deref());
        let Some(memory) = &self.memory else {
            return (names, None);
        };
        let ranges = voices::embedding_ranges(turns);
        if ranges.is_empty() {
            return (names, None);
        }
        let failed = |e: &dyn std::fmt::Display| {
            warn!("Voices not recognized: {e}");
            Some(format!(
                "Voices not recognized, they keep their number: {e}"
            ))
        };
        let vectors = match self.vectors(wav, &ranges) {
            Ok(vectors) => vectors,
            Err(e) => return (names, failed(&e)),
        };
        let named = with_store(memory, |store| {
            store.name_voices(
                self.project,
                names.clone(),
                turns,
                &vectors,
                self.alone.as_deref(),
                self.guest.as_deref(),
                Utc::now(),
            )
        });
        match named {
            Ok((named, people)) => {
                if !people.is_empty() {
                    info!("Voices: {} recognized of {}", people.len(), vectors.len());
                }
                (named, None)
            }
            Err(e) => (names, failed(&e)),
        }
    }
}

fn count(turns: &[Turn]) -> usize {
    turns
        .iter()
        .map(|t| t.speaker)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// The VAD's spans of a track (in samples) cut where the voice changes
/// (`voices::plan_units`), back in samples within the track.
pub fn plan_in_samples(
    spans: Vec<Range<usize>>,
    turns: &[Turn],
    energy: &[f32],
    total: usize,
) -> Vec<Range<usize>> {
    let per_ms = RATE / 1000;
    let vad: Vec<Span> = spans
        .iter()
        .map(|span| {
            Span::new(
                (span.start / per_ms) as i64,
                span.end.div_ceil(per_ms) as i64,
            )
        })
        .collect();
    voices::plan_units(&vad, turns, energy)
        .into_iter()
        .map(|unit| {
            let at = |ms: i64| (ms.max(0) as usize * per_ms).min(total);
            at(unit.start)..at(unit.end)
        })
        .filter(|unit| unit.start < unit.end)
        .collect()
}

/// The energy curve `plan_units` reads, for 16 kHz samples.
pub fn energy(samples: &[f32]) -> Vec<f32> {
    voices::energy_curve(samples, RATE)
}

/// The name of a lone voice and the only guest of a meeting: the guest when
/// there is exactly one, else the label of the track (VueFichiers.swift).
pub fn lone_names(guests: &[String], label: &str) -> (Option<String>, Option<String>) {
    let guest = match guests {
        [one] if !one.trim().is_empty() => Some(one.trim().to_string()),
        _ => None,
    };
    let alone = guest.clone().or_else(|| {
        let label = label.trim();
        (!label.is_empty()).then(|| label.to_string())
    });
    (alone, guest)
}

/* ---------- a project already in the library ---------- */

/// The audio a separation of `project` listens to: the others' track of a
/// meeting, the source of a file.
pub fn audio_of(project: &Project) -> Result<PathBuf, VoiceError> {
    let source = project
        .source
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| VoiceError::Io("the project has no audio".into()))?;
    let audio = if project.meeting.is_some() {
        others_track(&source)
    } else {
        Some(source)
    };
    audio
        .filter(|path| path.is_file())
        .ok_or_else(|| VoiceError::Io("the project's audio is gone".into()))
}

/// The others' track of the recording `source` belongs to: `autres/*.wav`
/// next to its folder.
fn others_track(source: &Path) -> Option<PathBuf> {
    let folder = OTHERS.to_lowercase();
    let parent = source.parent()?;
    if parent.file_name()? == folder.as_str() {
        return Some(source.to_path_buf());
    }
    let mut wavs: Vec<PathBuf> = std::fs::read_dir(parent.parent()?.join(folder))
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    wavs.sort();
    wavs.into_iter().next()
}

/// The segments a separation names: in a meeting of two tracks, the
/// others' ones not named yet; otherwise every one, as "Distinguer les
/// voix" does (`distinguerVoix`, VueFichiers.swift).
fn targets(project: &Project) -> Vec<usize> {
    let others = format!("{OTHERS} : ");
    let me = format!("{ME} : ");
    let two_tracks = project.meeting.is_some()
        && project
            .segments
            .iter()
            .any(|s| s.text.starts_with(&others) || s.text.starts_with(&me));
    project
        .segments
        .iter()
        .enumerate()
        .filter(|(_, s)| !two_tracks || (s.speaker.is_none() && s.text.starts_with(&others)))
        .map(|(index, _)| index)
        .collect()
}

/// The segments of `project` with their voices told apart from `wav`, and
/// why no voice was recognized, if so. `OneVoice` when nothing got a name
/// (`distinguerVoix`, VueFichiers.swift).
pub fn separated_segments(
    pass: &VoicePass<'_>,
    wav: &Path,
    project: &Project,
    progress: &dyn Fn(u8),
) -> Result<(Vec<murmur_core::Segment>, Option<String>), VoiceError> {
    let turns = pass.turns(wav, progress)?;
    let targets = targets(project);
    let spans: Vec<Span> = targets
        .iter()
        .map(|&i| Span::new(project.segments[i].start, project.segments[i].end))
        .collect();
    let (names, problem) = pass.name(wav, &spans, &turns);
    if !names.iter().any(Option::is_some) {
        return Err(VoiceError::OneVoice);
    }
    let others = format!("{OTHERS} : ");
    let mut segments = project.segments.clone();
    for (&index, name) in targets.iter().zip(names) {
        let Some(name) = name else { continue };
        let segment = &mut segments[index];
        if let Some(text) = segment.text.strip_prefix(&others) {
            segment.text = text.to_string();
        }
        segment.speaker = Some(name);
    }
    Ok((segments, problem))
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::{MeetingInfo, Segment};
    use std::cell::RefCell;

    type Embed = dyn Fn(&[Vec<Span>]) -> Result<Vec<Option<Embedding>>, VoiceError>;

    /// The helper as two closures, and what it was asked.
    struct Fake {
        analyse: Box<dyn Fn() -> Result<Analysis, VoiceError>>,
        embeddings: Box<Embed>,
        asked: RefCell<Vec<Vec<Vec<Span>>>>,
    }

    impl VoiceTool for Fake {
        fn analyse(&self, _wav: &Path) -> Result<Analysis, VoiceError> {
            (self.analyse)()
        }
        fn embeddings(
            &self,
            _wav: &Path,
            units: &[Vec<Span>],
        ) -> Result<Vec<Option<Embedding>>, VoiceError> {
            self.asked.borrow_mut().push(units.to_vec());
            (self.embeddings)(units)
        }
    }

    fn turn(start: f64, end: f64, speaker: i64) -> ToolTurn {
        ToolTurn {
            start,
            end,
            speaker,
        }
    }

    /// Two people of 20 s each, the second split by the helper into voices
    /// 1 and 2.
    fn dialogue() -> Analysis {
        Analysis {
            duration: 60.0,
            turns: vec![turn(0.0, 20.0, 0), turn(20.0, 30.0, 1), turn(30.0, 40.0, 2)],
        }
    }

    /// Voice 0 is one person, voices 1 and 2 another.
    fn vector_of(spans: &[Span]) -> Option<Embedding> {
        let first = spans.first()?;
        let mut v = vec![0.0; 3];
        v[if first.start < 20_000 { 0 } else { 1 }] = 1.0;
        Some(v)
    }

    fn fake(analysis: Analysis) -> Fake {
        Fake {
            analyse: Box::new(move || Ok(analysis.clone())),
            embeddings: Box::new(|units| Ok(units.iter().map(|u| vector_of(u)).collect())),
            asked: RefCell::new(Vec::new()),
        }
    }

    fn pass<'a>(tool: &'a Fake, memory: Option<PathBuf>) -> VoicePass<'a> {
        VoicePass {
            tool,
            memory,
            project: Uuid::new_v4(),
            alone: Some("Autres".into()),
            guest: None,
        }
    }

    #[test]
    fn voices_split_by_the_helper_are_joined_then_named_by_time_spoken() {
        let tool = fake(dialogue());
        let pass = pass(&tool, None);
        let turns = pass.turns(Path::new("x.wav"), &|_| {}).unwrap();
        assert_eq!(count(&turns), 2, "voices 1 and 2 are one person");
        let segments = [Span::new(0, 20_000), Span::new(21_000, 39_000)];
        let (names, problem) = pass.name(Path::new("x.wav"), &segments, &turns);
        assert_eq!(
            names,
            [Some("Intervenant 1".into()), Some("Intervenant 2".into())]
        );
        assert_eq!(problem, None);
        assert_eq!(tool.asked.borrow().len(), 1, "no memory: one call to join");
    }

    #[test]
    fn a_voice_named_in_another_meeting_takes_its_name_back() {
        let dir = tempfile::tempdir().unwrap();
        let memory = dir.path().join(voiceprints::FILE_NAME);
        let earlier = Uuid::new_v4();
        with_store(&memory, |store| {
            store.note(
                earlier,
                vec![voiceprints::Voice {
                    number: 0,
                    vector: vec![0.0, 1.0, 0.0],
                    ranges: vec![vec![0, 5000]],
                    initial: Some("Intervenant 1".into()),
                    sure: false,
                }],
                Utc::now(),
            );
            let mut said = Segment::new("Bonjour.", 0, 5000);
            said.speaker = Some("Camille".into());
            store.synchronize(earlier, &[said], Utc::now());
        })
        .unwrap();

        let tool = fake(dialogue());
        let pass = pass(&tool, Some(memory.clone()));
        let turns = pass.turns(Path::new("x.wav"), &|_| {}).unwrap();
        let segments = [Span::new(0, 20_000), Span::new(21_000, 39_000)];
        let (names, problem) = pass.name(Path::new("x.wav"), &segments, &turns);
        assert_eq!(
            names,
            [Some("Intervenant 1".into()), Some("Camille".into())]
        );
        assert_eq!(problem, None);
        assert_eq!(
            tool.asked.borrow().len(),
            2,
            "a second call on the joined voices"
        );
        let noted = read_store(&memory).unwrap();
        assert!(noted.projects.iter().any(|p| p.id == pass.project));
    }

    #[test]
    fn failed_vectors_keep_the_helper_voices_and_the_numbers() {
        let mut tool = fake(dialogue());
        tool.embeddings = Box::new(|_| {
            Err(VoiceError::Failed {
                code: Some(1),
                stderr: "murmur-voix: engine".into(),
            })
        });
        let dir = tempfile::tempdir().unwrap();
        let pass = pass(&tool, Some(dir.path().join(voiceprints::FILE_NAME)));
        let turns = pass.turns(Path::new("x.wav"), &|_| {}).unwrap();
        assert_eq!(count(&turns), 3, "not joined, not lost");
        let (names, problem) = pass.name(Path::new("x.wav"), &[Span::new(0, 20_000)], &turns);
        assert_eq!(names, [Some("Intervenant 1".into())]);
        assert!(problem.unwrap().contains("code 1"));
    }

    #[test]
    fn the_answers_of_the_helper_are_checked() {
        let good = br#"{"duration":10.0,"turns":[{"start":0.5,"end":4.0,"speaker":0}]}"#;
        assert_eq!(parse_analysis(good).unwrap().turns.len(), 1);
        for bad in [
            &br#"{"duration":10.0,"turns":[{"start":0.5,"end":12.0,"speaker":0}]}"#[..],
            br#"{"duration":10.0,"turns":[{"start":4.0,"end":1.0,"speaker":0}]}"#,
            br#"{"duration":10.0,"turns":[{"start":1.0,"end":2.0,"speaker":-1}]}"#,
            br#"{"duration":-1,"turns":[]}"#,
            b"not json",
        ] {
            assert!(
                matches!(parse_analysis(bad), Err(VoiceError::Invalid(_))),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }

        let vector = vec![0.5f32; EMBEDDING_DIM];
        let doc = serde_json::json!({"dim": EMBEDDING_DIM, "vectors": [vector, null]}).to_string();
        let read = parse_embeddings(doc.as_bytes(), 2).unwrap();
        assert_eq!(read[0].as_ref().map(Vec::len), Some(EMBEDDING_DIM));
        assert_eq!(read[1], None);
        assert!(parse_embeddings(doc.as_bytes(), 3).is_err(), "one per unit");
        let short = serde_json::json!({"dim": EMBEDDING_DIM, "vectors": [[1.0, 2.0]]}).to_string();
        assert!(parse_embeddings(short.as_bytes(), 1).is_err());
        let other = serde_json::json!({"dim": 192, "vectors": []}).to_string();
        assert!(parse_embeddings(other.as_bytes(), 0).is_err());
    }

    #[test]
    fn units_are_sent_in_seconds() {
        let json = spans_json(&[vec![Span::new(31, 8873), Span::new(16_872, 22_981)]]);
        assert_eq!(
            json,
            r#"[[{"end":8.873,"start":0.031},{"end":22.981,"start":16.872}]]"#
        );
    }

    #[test]
    fn the_helper_is_taken_from_the_variable_first() {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("murmur-voix");
        std::fs::write(&tool, b"").unwrap();
        let bundled = dir.path().join("bundled");
        std::fs::write(&bundled, b"").unwrap();
        assert_eq!(
            pick_tool(Some(tool.clone().into()), Some(bundled.clone())),
            Some(tool)
        );
        assert_eq!(
            pick_tool(Some("".into()), Some(bundled.clone())),
            Some(bundled)
        );
        assert_eq!(pick_tool(Some(dir.path().join("none").into()), None), None);
        assert_eq!(pick_tool(None, Some(dir.path().join("gone"))), None);
    }

    #[test]
    fn a_lone_voice_takes_the_only_guest_or_the_track() {
        assert_eq!(
            lone_names(&["Jeanne".into()], "Autres"),
            (Some("Jeanne".into()), Some("Jeanne".into()))
        );
        assert_eq!(
            lone_names(&["A".into(), "B".into()], "Autres"),
            (Some("Autres".into()), None)
        );
        assert_eq!(lone_names(&[], ""), (None, None));
    }

    #[test]
    fn units_stay_within_the_track_and_cut_where_the_voice_changes() {
        // One span of 10 s, two voices of 5 s each.
        let turns = [Turn::new(0, 5000, 0), Turn::new(5000, 10_000, 1)];
        let total = 10 * RATE;
        let units = plan_in_samples(std::iter::once(0..total).collect(), &turns, &[], total);
        assert_eq!(units, [0..5000 * 16, 5000 * 16..total]);
        // Without turns, a short span is left whole.
        let short = plan_in_samples(std::iter::once(160..320).collect(), &[], &[], total);
        assert_eq!((short.len(), short[0].clone()), (1, 160..320));
    }

    fn meeting(segments: Vec<Segment>) -> Project {
        let mut project = Project::new("Point", "fr", Utc::now());
        project.meeting = Some(MeetingInfo::new(Utc::now()));
        project.segments = segments;
        project
    }

    #[test]
    fn a_meeting_names_the_others_segments_only() {
        let project = meeting(vec![
            Segment::new("Autres : Bonjour.", 0, 20_000),
            Segment::new("Moi : Salut.", 20_000, 21_000),
            Segment::new("Autres : On commence.", 21_000, 39_000),
        ]);
        let tool = fake(dialogue());
        let pass = pass(&tool, None);
        let (segments, problem) =
            separated_segments(&pass, Path::new("x.wav"), &project, &|_| {}).unwrap();
        assert_eq!(problem, None);
        assert_eq!(segments[0].text, "Bonjour.");
        assert_eq!(segments[0].speaker.as_deref(), Some("Intervenant 1"));
        assert_eq!(segments[1], project.segments[1], "Moi is never separated");
        assert_eq!(segments[2].speaker.as_deref(), Some("Intervenant 2"));
    }

    #[test]
    fn a_file_with_one_voice_has_nothing_to_tell_apart() {
        let mut project = Project::new("Fichier", "fr", Utc::now());
        project.segments = vec![Segment::new("Bonjour.", 0, 5000)];
        let tool = fake(Analysis {
            duration: 10.0,
            turns: vec![turn(0.0, 5.0, 0)],
        });
        let mut pass = pass(&tool, None);
        pass.alone = None;
        assert_eq!(
            separated_segments(&pass, Path::new("x.wav"), &project, &|_| {}),
            Err(VoiceError::OneVoice)
        );
    }

    #[test]
    fn a_meeting_finds_its_others_track() {
        let dir = tempfile::tempdir().unwrap();
        let others = dir.path().join("autres");
        let me = dir.path().join("moi");
        std::fs::create_dir_all(&others).unwrap();
        std::fs::create_dir_all(&me).unwrap();
        std::fs::write(others.join("a.wav"), b"").unwrap();
        std::fs::write(me.join("m.wav"), b"").unwrap();
        let mut project = meeting(Vec::new());
        project.source = Some(me.join("m.wav").to_string_lossy().into_owned());
        assert_eq!(audio_of(&project).unwrap(), others.join("a.wav"));
        project.meeting = None;
        assert_eq!(audio_of(&project).unwrap(), me.join("m.wav"));
        project.source = Some(dir.path().join("gone.wav").to_string_lossy().into_owned());
        assert!(matches!(audio_of(&project), Err(VoiceError::Io(_))));
    }

    #[test]
    fn a_converted_copy_is_removed_and_a_ready_wav_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let ready = dir.path().join("ready.wav");
        crate::audio_toolkit::save_wav_file(&ready, &[0.0; 1600]).unwrap();
        let wav = ToolWav::prepare(&ready).unwrap();
        assert_eq!(wav.path(), ready);
        drop(wav);
        assert!(ready.is_file());

        let stereo = dir.path().join("stereo.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&stereo, spec).unwrap();
        for _ in 0..44_100 {
            writer.write_sample(0i16).unwrap();
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
        let wav = ToolWav::prepare(&stereo).unwrap();
        let copy = wav.path().to_path_buf();
        let spec = hound::WavReader::open(&copy).unwrap().spec();
        assert_eq!((spec.sample_rate, spec.channels), (16_000, 1));
        drop(wav);
        assert!(!copy.exists(), "the temporary copy is gone");
        assert!(stereo.is_file());
    }

    #[test]
    fn the_end_of_stderr_is_kept_without_the_audio_path() {
        let wav = Path::new("/tmp/Réunion secrète.wav");
        let stderr = format!(
            "{}\nmurmur-voix: cannot read {}",
            "x".repeat(400),
            wav.display()
        );
        let tail = stderr_tail(stderr.as_bytes(), wav);
        assert!(tail.ends_with("cannot read <audio>"));
        assert!(!tail.contains("secrète"));
        assert_eq!(tail.chars().count(), STDERR_TAIL);
    }

    /// A shell script in place of the helper: exit codes, stdin, stdout.
    #[cfg(unix)]
    fn script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("murmur-voix");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn the_helper_runs_as_a_process_and_its_failures_are_told() {
        let dir = tempfile::tempdir().unwrap();
        let helper = |exe: PathBuf| Helper {
            exe,
            segmentation: dir.path().join("model.onnx"),
            embedding: dir.path().join("e.onnx"),
        };
        let wav = dir.path().join("son.wav");

        let ok = helper(script(
            dir.path(),
            r#"[ "$1" = analyse ] || exit 2
echo '{"duration":3.0,"turns":[{"start":0.0,"end":2.5,"speaker":0}]}'"#,
        ));
        assert_eq!(ok.analyse(&wav).unwrap().turns.len(), 1);

        let refused = helper(script(
            dir.path(),
            "echo \"murmur-voix: not a 16 kHz WAV: ${10}\" >&2\nexit 3",
        ));
        match refused.analyse(&wav) {
            Err(VoiceError::Failed {
                code: Some(3),
                stderr,
            }) => assert_eq!(stderr, "murmur-voix: not a 16 kHz WAV: <audio>"),
            other => panic!("{other:?}"),
        }

        // The spans arrive on stdin; the answer is checked against them.
        let echo = helper(script(
            dir.path(),
            r#"read spans
case "$spans" in *16.872*) ;; *) exit 3 ;; esac
printf '{"dim":512,"vectors":[null]}\n'"#,
        ));
        let units = [vec![Span::new(16_872, 22_981)]];
        assert_eq!(echo.embeddings(&wav, &units).unwrap(), [None]);
        assert!(matches!(
            echo.embeddings(&wav, &[vec![Span::new(0, 1000)]]),
            Err(VoiceError::Failed { code: Some(3), .. })
        ));

        let garbled = helper(script(dir.path(), "echo '{\"duration\":'"));
        assert!(matches!(garbled.analyse(&wav), Err(VoiceError::Invalid(_))));
    }
}
