// Filled by workstream L (library, editor, files, exports).

//! Transcription of audio and video files into the library: a queue that
//! runs one file at a time with the transcription model of the dictation, in
//! `FileSettings::language`. Files dropped on the window come from Tauri's
//! drag and drop event (the paths) and go to `queue_files`.
//!
//! Progress: `FileJobsChanged` is the one event of this family, at most four a
//! second while a file is transcribed. A finished file is a project of the
//! library (`FileJobState::Done`), whose `revision` grows as for any save.
//! After it: `FileSettings::auto_cleanup` (`klythi_core::editing::clean`),
//! then `FileSettings::auto_export`.
//!
//! Replaces Handy's `commands::history::transcribe_file`, which put a file in
//! the dictation history: to retire.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use klythi_core::{editing, tracks, DetailedSegment, Project};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use uuid::Uuid;

use super::{ApiError, ApiErrorCode, ApiResult};
use crate::klythi_settings::FileSettings;
use crate::managers::transcription::{
    panic_payload_message, ChunkControl, SpokenSpan, TranscriptionManager,
};
use crate::meetings::{pipeline, MeetingManager};
use crate::settings::get_settings;

/// How often a job reports its progress, at most (the contract: four a
/// second).
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// How often a waiting job checks whether dictation is done
/// (`meetings::TrackControl` waits the same way).
const DICTATION_POLL: Duration = Duration::from_millis(200);

/// Extensions accepted, lowercase, without the dot. The Mac takes any audio
/// or video type; these are the ones the decoder reads.
pub const FILE_EXTENSIONS: &[&str] = &[
    "wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wma", "mp4", "m4v", "mov", "mkv", "webm",
    "avi", "wmv",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FileJobState {
    /// In the queue.
    Waiting,
    /// 0 to 100.
    Transcribing {
        percent: u8,
    },
    /// Saved to the library.
    Done {
        project_id: String,
    },
    Cancelled,
    /// Unreadable, empty, or the model failed; worded for the user.
    Failed {
        message: String,
    },
}

/// One request of the queue: one file, or several files as the tracks of one
/// project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct FileJob {
    pub id: String,
    /// File names, for the row.
    pub names: Vec<String>,
    pub state: FileJobState,
}

/// The whole queue, in order, on every change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type, Event)]
pub struct FileJobsChanged {
    pub jobs: Vec<FileJob>,
}

// MARK: Queue

struct Entry {
    job: FileJob,
    paths: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    entries: Vec<Entry>,
    last_progress: Option<Instant>,
}

/// What the queue needs from the app, so a test can stand in for the engine.
trait Backend: Send + Sync {
    fn has_model(&self) -> bool;
    fn dictation_busy(&self) -> bool;
    fn decode(&self, path: &Path) -> Result<Vec<f32>>;
    /// The spans of speech and the language they were transcribed in.
    /// `None` when `control` stopped it.
    fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        control: &dyn ChunkControl,
    ) -> Result<Option<(Vec<SpokenSpan>, String)>>;
    /// Holds (or frees) the model: it can't change or unload while held.
    fn hold_model(&self, held: bool);
    fn settings(&self) -> FileSettings;
    /// Saves the project to the library and tells the screens.
    fn save(&self, project: &Project) -> Result<()>;
    fn emit(&self, jobs: Vec<FileJob>);
}

#[derive(Default)]
struct Queue {
    inner: Mutex<Inner>,
    wake: Condvar,
}

/// What a job came to, when it did not fail.
enum Outcome {
    Saved(String),
    Cancelled,
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn jobs(inner: &Inner) -> Vec<FileJob> {
        inner.entries.iter().map(|e| e.job.clone()).collect()
    }

    fn list(&self) -> Vec<FileJob> {
        Self::jobs(&self.lock())
    }

    fn add(
        &self,
        backend: &dyn Backend,
        paths: Vec<String>,
        as_tracks: bool,
    ) -> ApiResult<Vec<FileJob>> {
        let files = paths
            .iter()
            .map(|p| validate(p))
            .collect::<ApiResult<Vec<PathBuf>>>()?;
        if files.is_empty() {
            return Err(invalid("No file to transcribe"));
        }
        if !backend.has_model() {
            return Err(ApiError::new(
                ApiErrorCode::NoTranscriptionModel,
                "No transcription model is chosen",
            ));
        }
        let groups: Vec<Vec<PathBuf>> = if as_tracks {
            vec![files]
        } else {
            files.into_iter().map(|f| vec![f]).collect()
        };
        let added: Vec<FileJob> = groups
            .iter()
            .map(|group| FileJob {
                id: Uuid::new_v4().to_string(),
                names: group.iter().map(|p| file_name(p)).collect(),
                state: FileJobState::Waiting,
            })
            .collect();
        let all = {
            let mut inner = self.lock();
            for (job, paths) in added.iter().zip(groups) {
                inner.entries.push(Entry {
                    job: job.clone(),
                    paths,
                    cancel: Arc::new(AtomicBool::new(false)),
                });
            }
            Self::jobs(&inner)
        };
        backend.emit(all);
        self.wake.notify_all();
        Ok(added)
    }

    /// Sets a job's state. A progress report is dropped when one went out
    /// less than `PROGRESS_EVERY` ago; any other change goes out at once.
    fn set_state(&self, backend: &dyn Backend, id: &str, state: FileJobState) {
        let all = {
            let mut inner = self.lock();
            let progress = matches!(state, FileJobState::Transcribing { .. });
            let Some(entry) = inner.entries.iter_mut().find(|e| e.job.id == id) else {
                return;
            };
            if entry.job.state == state {
                return;
            }
            entry.job.state = state;
            let now = Instant::now();
            if progress
                && inner
                    .last_progress
                    .is_some_and(|last| now.duration_since(last) < PROGRESS_EVERY)
            {
                return;
            }
            if progress {
                inner.last_progress = Some(now);
            }
            Self::jobs(&inner)
        };
        backend.emit(all);
    }

    fn cancel(&self, backend: &dyn Backend, id: &str) -> ApiResult<()> {
        {
            let mut inner = self.lock();
            let entry = inner
                .entries
                .iter_mut()
                .find(|e| e.job.id == id)
                .ok_or_else(|| not_found(id))?;
            match entry.job.state {
                FileJobState::Waiting => {
                    entry.job.state = FileJobState::Cancelled;
                    entry.cancel.store(true, Ordering::Release);
                }
                // The worker notices at its next check and reports it.
                FileJobState::Transcribing { .. } => entry.cancel.store(true, Ordering::Release),
                _ => return Ok(()),
            }
        }
        let all = self.list();
        backend.emit(all);
        Ok(())
    }

    fn dismiss(&self, backend: &dyn Backend, id: &str) -> ApiResult<()> {
        {
            let mut inner = self.lock();
            let at = inner
                .entries
                .iter()
                .position(|e| e.job.id == id)
                .ok_or_else(|| not_found(id))?;
            if matches!(
                inner.entries[at].job.state,
                FileJobState::Waiting | FileJobState::Transcribing { .. }
            ) {
                return Err(ApiError::new(
                    ApiErrorCode::Busy,
                    format!("The job {id} is still waiting or running"),
                ));
            }
            inner.entries.remove(at);
        }
        let all = self.list();
        backend.emit(all);
        Ok(())
    }

    /// The next waiting job, with what it needs.
    fn next_waiting(&self) -> Option<(String, Vec<PathBuf>, Arc<AtomicBool>)> {
        self.lock()
            .entries
            .iter()
            .find(|e| e.job.state == FileJobState::Waiting)
            .map(|e| (e.job.id.clone(), e.paths.clone(), Arc::clone(&e.cancel)))
    }

    /// Runs the first waiting job to its end. `false` when none waited.
    fn run_next(&self, backend: &dyn Backend) -> bool {
        let Some((id, paths, cancel)) = self.next_waiting() else {
            return false;
        };
        backend.hold_model(true);
        self.set_state(backend, &id, FileJobState::Transcribing { percent: 0 });
        let state = match self.transcribe(backend, &id, &paths, &cancel) {
            Ok(Outcome::Saved(project_id)) => FileJobState::Done { project_id },
            Ok(Outcome::Cancelled) => FileJobState::Cancelled,
            Err(e) => {
                log::error!("File job {id} failed: {e:#}");
                FileJobState::Failed {
                    message: format!("{e:#}"),
                }
            }
        };
        // Kept for the next waiting job, freed when the queue runs dry.
        backend.hold_model(self.next_waiting().is_some());
        self.set_state(backend, &id, state);
        true
    }

    fn transcribe(
        &self,
        backend: &dyn Backend,
        id: &str,
        paths: &[PathBuf],
        cancel: &AtomicBool,
    ) -> Result<Outcome> {
        let started = Instant::now();
        let mut tracks = Vec::new();
        let mut language = String::new();
        let settings = backend.settings();
        let mut audio_secs: f64 = 0.0;
        for (index, path) in paths.iter().enumerate() {
            if cancel.load(Ordering::Acquire) {
                return Ok(Outcome::Cancelled);
            }
            let name = file_name(path);
            let samples = decode(backend, path)?;
            if cancel.load(Ordering::Acquire) {
                return Ok(Outcome::Cancelled);
            }
            audio_secs = audio_secs.max(samples.len() as f64 / 16_000.0);
            let control = Control {
                queue: self,
                backend,
                id,
                cancel,
                index,
                count: paths.len(),
            };
            let Some((spans, spoken)) = backend
                .transcribe(&samples, settings.language.as_deref(), &control)
                .map_err(|e| anyhow!("Transcription impossible pour {name} : {e:#}"))?
            else {
                return Ok(Outcome::Cancelled);
            };
            if language.is_empty() || language == "auto" {
                language = spoken;
            }
            let label = match paths.len() {
                1 => String::new(),
                _ => stem(&name),
            };
            tracks.push(pipeline::track_from_spans(&label, &spans));
        }
        let names: Vec<String> = paths.iter().map(|p| file_name(p)).collect();
        let project = build_project(
            &names,
            paths.first().map(PathBuf::as_path),
            tracks,
            &language,
            audio_secs,
            started.elapsed().as_secs_f64(),
            settings.auto_cleanup,
        )?;
        // Last chance to stop: after this the project is written whole.
        if cancel.load(Ordering::Acquire) {
            return Ok(Outcome::Cancelled);
        }
        backend.save(&project)?;
        if settings.auto_export {
            auto_export(&project, paths.first().map(PathBuf::as_path), &settings);
        }
        Ok(Outcome::Saved(project.id.to_string().to_uppercase()))
    }
}

/// One job's view of the engine: dictation first, cancel, progress.
struct Control<'a> {
    queue: &'a Queue,
    backend: &'a dyn Backend,
    id: &'a str,
    cancel: &'a AtomicBool,
    /// This file's rank among the files of the job.
    index: usize,
    count: usize,
}

impl ChunkControl for Control<'_> {
    fn proceed(&self) -> bool {
        // Dictation goes first, as for the meetings and the old file jobs.
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return false;
            }
            if !self.backend.dictation_busy() {
                return true;
            }
            thread::sleep(DICTATION_POLL);
        }
    }

    fn progress(&self, done: usize, total: usize) {
        if self.cancel.load(Ordering::Acquire) {
            return;
        }
        let own = (done * 100 / total.max(1)).min(100);
        let percent = ((self.index * 100 + own) / self.count.max(1)).min(100) as u8;
        self.queue.set_state(
            self.backend,
            self.id,
            FileJobState::Transcribing { percent },
        );
    }
}

/// Decodes a file; a malformed one may panic the decoder.
fn decode(backend: &dyn Backend, path: &Path) -> Result<Vec<f32>> {
    let name = file_name(path);
    let samples = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| backend.decode(path)))
        .unwrap_or_else(|payload| Err(anyhow!("{}", panic_payload_message(payload.as_ref()))))
        .map_err(|e| anyhow!("Fichier illisible : {name} ({e:#})"))?;
    if samples.is_empty() {
        return Err(anyhow!("Fichier vide : {name} ne contient aucun son"));
    }
    Ok(samples)
}

/// The library project of a transcribed file, or of several files merged as
/// tracks: no meeting, in the Mac's format. Cleaning is the setting's, so the
/// words stay available when it is off.
fn build_project(
    names: &[String],
    source: Option<&Path>,
    tracks: Vec<tracks::Track>,
    language: &str,
    audio_secs: f64,
    processing_secs: f64,
    cleanup: bool,
) -> Result<Project> {
    let detailed: Vec<DetailedSegment> = tracks::merge(tracks)
        .into_iter()
        .filter(|d| !d.segment.text.trim().is_empty())
        .collect();
    if detailed.is_empty() {
        return Err(anyhow!("Aucune parole reconnue dans {}", names.join(", ")));
    }
    let segments: Vec<_> = detailed.iter().map(|d| d.segment.clone()).collect();
    let title = match names {
        [one] => one.clone(),
        many => many.iter().map(|n| stem(n)).collect::<Vec<_>>().join(", "),
    };
    let language = match language {
        "" | "auto" => "fr",
        language => language,
    };
    let now = chrono::SubsecRound::trunc_subsecs(chrono::Utc::now(), 0);
    let mut project = Project::new(title, language, now);
    project.source = source.map(|p| p.to_string_lossy().into_owned());
    project.segments = if cleanup {
        editing::clean(&segments)
    } else {
        segments
    };
    project.detailed = detailed;
    project.audio_duration = Some(audio_secs);
    project.processing_duration = Some(processing_secs);
    Ok(project)
}

/// `FileSettings::auto_export`: each format next to the media (or in the
/// chosen folder), under the media's name, never over a file already there
/// (the Mac's point 33). The project is saved by now: a failure here is
/// logged, it does not fail the job.
fn auto_export(project: &Project, media: Option<&Path>, settings: &FileSettings) {
    let Some(media) = media else { return };
    let dir = match settings
        .auto_export_dir
        .as_deref()
        .filter(|d| !d.trim().is_empty())
    {
        Some(dir) => PathBuf::from(dir),
        None => media.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let base = stem(&file_name(media));
    for format in &settings.auto_export_formats {
        let result = super::export::render_bytes(project, *format, &settings.export_options)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let name = format!("{base}.{}", super::export::extension(*format));
                klythi_core::export::write_new(&dir.join(name), &bytes).map_err(|e| e.to_string())
            });
        match result {
            // Not the path: its name is the title of the project.
            Ok(_) => log::info!("Auto export of {format:?} written for {}", project.id),
            // Not the error either: it quotes the path.
            Err(_) => log::warn!("Auto export of {format:?} for {} failed", project.id),
        }
    }
}

// MARK: Checks

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

fn not_found(id: &str) -> ApiError {
    ApiError::new(ApiErrorCode::NotFound, format!("No file job {id}"))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// A name without its last extension.
fn stem(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].to_string(),
        _ => name.to_string(),
    }
}

/// A path from the interface: absolute, a file, an accepted extension, not
/// empty.
fn validate(path: &str) -> ApiResult<PathBuf> {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(invalid(format!("Not an absolute path: {}", path.display())));
    }
    let meta = std::fs::metadata(&path)
        .map_err(|e| invalid(format!("Cannot read {}: {e}", path.display())))?;
    if !meta.is_file() {
        return Err(invalid(format!("{} is not a file", path.display())));
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !FILE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(invalid(format!(
            "{} is not an audio or video file the app reads",
            path.display()
        )));
    }
    if meta.len() == 0 {
        return Err(invalid(format!("{} is empty", path.display())));
    }
    Ok(path)
}

// MARK: Production backend

struct AppBackend {
    app: AppHandle,
}

impl Backend for AppBackend {
    // A model chosen and on disk, loaded or not: `transcribe_speech` loads it
    // (an idle engine has none loaded, which is not "no model").
    fn has_model(&self) -> bool {
        let selected = crate::settings::get_settings(&self.app).selected_model;
        !selected.is_empty()
            && self
                .app
                .try_state::<Arc<crate::managers::model::ModelManager>>()
                .is_some_and(|m| m.get_model_path(&selected).is_ok())
    }

    fn dictation_busy(&self) -> bool {
        crate::tray::dictation_in_progress(&self.app)
    }

    fn decode(&self, path: &Path) -> Result<Vec<f32>> {
        crate::audio_toolkit::decode_audio_file(path)
    }

    fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        control: &dyn ChunkControl,
    ) -> Result<Option<(Vec<SpokenSpan>, String)>> {
        let tm = self
            .app
            .try_state::<Arc<TranscriptionManager>>()
            .ok_or_else(|| anyhow!("The transcription engine is not ready"))?;
        Ok(tm
            .transcribe_speech_in(samples, language, control)?
            .map(|speech| (speech.spans, speech.language)))
    }

    fn hold_model(&self, held: bool) {
        if let Some(tm) = self.app.try_state::<Arc<TranscriptionManager>>() {
            tm.set_file_job_active(held);
        }
    }

    fn settings(&self) -> FileSettings {
        get_settings(&self.app).klythi.files
    }

    fn save(&self, project: &Project) -> Result<()> {
        let meetings = self.app.state::<Arc<MeetingManager>>();
        meetings
            .library()
            .save(project.clone())
            .map_err(|e| anyhow!("Transcription non gardée dans la bibliothèque : {e}"))?;
        meetings.touch_library();
        super::voices::learn_from_project(&self.app, project);
        Ok(())
    }

    fn emit(&self, jobs: Vec<FileJob>) {
        if let Err(e) = (FileJobsChanged { jobs }).emit(&self.app) {
            log::error!("Failed to emit the file jobs: {e}");
        }
    }
}

/// The one queue and its worker, started with the first file.
fn queue(app: &AppHandle) -> ApiResult<Arc<Queue>> {
    static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
    if let Some(queue) = QUEUE.get() {
        return Ok(Arc::clone(queue));
    }
    let queue = Arc::new(Queue::default());
    let worker = Arc::clone(&queue);
    let backend = AppBackend { app: app.clone() };
    thread::Builder::new()
        .name("file-jobs".into())
        .spawn(move || loop {
            while worker.run_next(&backend) {}
            let inner = worker.lock();
            // A job added between the last check and this wait would wake
            // nobody: look again under the lock.
            if inner
                .entries
                .iter()
                .any(|e| e.job.state == FileJobState::Waiting)
            {
                continue;
            }
            drop(worker.wake.wait(inner).unwrap_or_else(|e| e.into_inner()));
        })
        .map_err(|e| {
            ApiError::new(
                ApiErrorCode::Internal,
                format!("Cannot start the queue: {e}"),
            )
        })?;
    Ok(Arc::clone(QUEUE.get_or_init(|| queue)))
}

// MARK: Commands

/// Adds files to the queue and returns their jobs. One job per file; with
/// `as_tracks`, one job for all of them, each file a track labelled with its
/// name and merged in time order (what the Mac does for several files
/// dropped at once). `InvalidInput` for an empty list, a missing file or an
/// extension outside `FILE_EXTENSIONS` (nothing is queued then);
/// `NoTranscriptionModel`. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn queue_files(app: AppHandle, paths: Vec<String>, as_tracks: bool) -> ApiResult<Vec<FileJob>> {
    queue(&app)?.add(&AppBackend { app }, paths, as_tracks)
}

/// The queue, finished jobs included until dismissed.
#[tauri::command]
#[specta::specta]
pub fn list_file_jobs(app: AppHandle) -> ApiResult<Vec<FileJob>> {
    Ok(queue(&app)?.list())
}

/// Cancels a waiting or running job; nothing is saved. The next one starts.
/// `NotFound`. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn cancel_file_job(app: AppHandle, id: String) -> ApiResult<()> {
    queue(&app)?.cancel(&AppBackend { app }, &id)
}

/// Removes a finished, cancelled or failed job from the list. `NotFound`;
/// `Busy` for a job still waiting or running. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn dismiss_file_job(app: AppHandle, id: String) -> ApiResult<()> {
    queue(&app)?.dismiss(&AppBackend { app }, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        saved: Mutex<Vec<Project>>,
        emitted: Mutex<Vec<Vec<FileJob>>>,
        settings: Mutex<Option<FileSettings>>,
        /// Cancels this job from inside its transcription.
        cancel_inside: Mutex<Option<(Arc<Queue>, String)>>,
        /// The language each transcription was asked for.
        languages: Mutex<Vec<Option<String>>>,
        /// Every hold and release of the model, in order.
        holds: Mutex<Vec<bool>>,
        /// Fails each transcription.
        fail: bool,
    }

    impl Backend for Fake {
        fn has_model(&self) -> bool {
            true
        }
        fn dictation_busy(&self) -> bool {
            false
        }
        fn decode(&self, path: &Path) -> Result<Vec<f32>> {
            crate::audio_toolkit::decode_audio_file(path)
        }
        fn transcribe(
            &self,
            samples: &[f32],
            language: Option<&str>,
            control: &dyn ChunkControl,
        ) -> Result<Option<(Vec<SpokenSpan>, String)>> {
            self.languages
                .lock()
                .unwrap()
                .push(language.map(str::to_string));
            if self.fail {
                return Err(anyhow!("engine down"));
            }
            if let Some((queue, id)) = self.cancel_inside.lock().unwrap().take() {
                queue.cancel(self, &id).unwrap();
            }
            if !control.proceed() {
                return Ok(None);
            }
            control.progress(samples.len(), samples.len());
            let span = SpokenSpan {
                start: 0,
                end: samples.len(),
                text: "Phrase de synthèse.".into(),
            };
            Ok(Some((vec![span], "fr".into())))
        }
        fn hold_model(&self, held: bool) {
            self.holds.lock().unwrap().push(held);
        }
        fn settings(&self) -> FileSettings {
            self.settings.lock().unwrap().clone().unwrap_or_default()
        }
        fn save(&self, project: &Project) -> Result<()> {
            self.saved.lock().unwrap().push(project.clone());
            Ok(())
        }
        fn emit(&self, jobs: Vec<FileJob>) {
            self.emitted.lock().unwrap().push(jobs);
        }
    }

    /// One second of a sine, 16 kHz mono, written by hound: nothing is played.
    fn write_wav(path: &Path) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..16_000 {
            let sample = (i as f32 * 440.0 * std::f32::consts::TAU / 16_000.0).sin();
            writer.write_sample((sample * 8000.0) as i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    fn path(dir: &tempfile::TempDir, name: &str) -> String {
        dir.path().join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn bad_paths_queue_nothing() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("good.wav"));
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        std::fs::write(dir.path().join("empty.wav"), "").unwrap();
        std::fs::create_dir(dir.path().join("folder.wav")).unwrap();
        let (queue, backend) = (Queue::default(), Fake::default());
        for bad in [
            "relative.wav".to_string(),
            path(&dir, "missing.wav"),
            path(&dir, "notes.txt"),
            path(&dir, "empty.wav"),
            path(&dir, "folder.wav"),
        ] {
            let error = queue
                .add(&backend, vec![path(&dir, "good.wav"), bad.clone()], false)
                .unwrap_err();
            assert_eq!(error.code, ApiErrorCode::InvalidInput, "{bad}");
        }
        assert_eq!(
            queue.add(&backend, vec![], false).unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
        assert!(queue.list().is_empty() && backend.emitted.lock().unwrap().is_empty());
    }

    #[test]
    fn an_unreadable_file_fails_and_the_next_one_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("broken.mp3"), b"not audio at all").unwrap();
        write_wav(&dir.path().join("Entretien.wav"));
        let (queue, backend) = (Queue::default(), Fake::default());
        let jobs = queue
            .add(
                &backend,
                vec![path(&dir, "broken.mp3"), path(&dir, "Entretien.wav")],
                false,
            )
            .unwrap();
        assert_eq!(jobs.len(), 2);
        while queue.run_next(&backend) {}
        let listed = queue.list();
        match &listed[0].state {
            FileJobState::Failed { message } => {
                assert!(message.contains("broken.mp3"), "{message}")
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        assert!(matches!(listed[1].state, FileJobState::Done { .. }));
        let saved = backend.saved.lock().unwrap();
        assert_eq!(saved.len(), 1);
        let project = &saved[0];
        assert!(project.meeting.is_none());
        assert_eq!(project.title, "Entretien.wav");
        assert_eq!(project.segments[0].text, "Phrase de synthèse.");
        assert_eq!(project.audio_duration, Some(1.0));
        // The state sent each time is the whole queue.
        assert!(backend
            .emitted
            .lock()
            .unwrap()
            .iter()
            .all(|jobs| jobs.len() == 2));
    }

    #[test]
    fn several_files_as_tracks_make_one_labelled_project() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("Claire.wav"));
        write_wav(&dir.path().join("Marc.wav"));
        let (queue, backend) = (Queue::default(), Fake::default());
        let jobs = queue
            .add(
                &backend,
                vec![path(&dir, "Claire.wav"), path(&dir, "Marc.wav")],
                true,
            )
            .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].names, ["Claire.wav", "Marc.wav"]);
        while queue.run_next(&backend) {}
        let saved = backend.saved.lock().unwrap();
        assert_eq!(saved[0].title, "Claire, Marc");
        let texts: Vec<&str> = saved[0].segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Claire : Phrase de synthèse.", "Marc : Phrase de synthèse."]
        );
    }

    #[test]
    fn a_cancelled_job_saves_nothing_and_the_next_one_starts() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"));
        write_wav(&dir.path().join("b.wav"));
        write_wav(&dir.path().join("c.wav"));
        let queue = Arc::new(Queue::default());
        let backend = Fake::default();
        let jobs = queue
            .add(
                &backend,
                vec![
                    path(&dir, "a.wav"),
                    path(&dir, "b.wav"),
                    path(&dir, "c.wav"),
                ],
                false,
            )
            .unwrap();
        // b is cancelled while waiting, a while running.
        queue.cancel(&backend, &jobs[1].id).unwrap();
        *backend.cancel_inside.lock().unwrap() = Some((Arc::clone(&queue), jobs[0].id.clone()));
        while queue.run_next(&backend) {}
        let states: Vec<FileJobState> = queue.list().into_iter().map(|j| j.state).collect();
        assert_eq!(states[0], FileJobState::Cancelled);
        assert_eq!(states[1], FileJobState::Cancelled);
        assert!(matches!(states[2], FileJobState::Done { .. }));
        assert_eq!(backend.saved.lock().unwrap().len(), 1);
        assert_eq!(
            queue.cancel(&backend, "unknown").unwrap_err().code,
            ApiErrorCode::NotFound
        );
    }

    #[test]
    fn the_files_language_reaches_the_engine() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"));
        let (queue, backend) = (Queue::default(), Fake::default());
        *backend.settings.lock().unwrap() = Some(FileSettings {
            language: Some("es".into()),
            ..FileSettings::default()
        });
        queue
            .add(&backend, vec![path(&dir, "a.wav")], false)
            .unwrap();
        while queue.run_next(&backend) {}
        assert_eq!(*backend.languages.lock().unwrap(), [Some("es".to_string())]);
    }

    #[test]
    fn the_model_is_held_during_jobs_and_freed_on_error_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"));
        write_wav(&dir.path().join("b.wav"));
        let queue = Arc::new(Queue::default());
        let backend = Fake::default();
        let jobs = queue
            .add(
                &backend,
                vec![path(&dir, "a.wav"), path(&dir, "b.wav")],
                false,
            )
            .unwrap();
        *backend.cancel_inside.lock().unwrap() = Some((Arc::clone(&queue), jobs[0].id.clone()));
        while queue.run_next(&backend) {}
        // a is cancelled with b waiting: still held; b ends the queue: freed.
        assert_eq!(*backend.holds.lock().unwrap(), [true, true, true, false]);

        let failing = Fake {
            fail: true,
            ..Fake::default()
        };
        queue
            .add(&failing, vec![path(&dir, "a.wav")], false)
            .unwrap();
        while queue.run_next(&failing) {}
        assert_eq!(*failing.holds.lock().unwrap(), [true, false]);
    }

    #[test]
    fn dismiss_refuses_a_job_in_progress_and_removes_a_finished_one() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"));
        let (queue, backend) = (Queue::default(), Fake::default());
        let id = queue
            .add(&backend, vec![path(&dir, "a.wav")], false)
            .unwrap()[0]
            .id
            .clone();
        assert_eq!(
            queue.dismiss(&backend, &id).unwrap_err().code,
            ApiErrorCode::Busy
        );
        queue.run_next(&backend);
        queue.dismiss(&backend, &id).unwrap();
        assert!(queue.list().is_empty());
        assert_eq!(
            queue.dismiss(&backend, &id).unwrap_err().code,
            ApiErrorCode::NotFound
        );
    }

    #[test]
    fn cleanup_and_auto_export_follow_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("Réunion.wav"));
        let (queue, backend) = (Queue::default(), Fake::default());
        *backend.settings.lock().unwrap() = Some(FileSettings {
            auto_export: true,
            auto_export_formats: vec![
                super::super::export::ExportFormat::Txt,
                super::super::export::ExportFormat::Srt,
            ],
            ..FileSettings::default()
        });
        queue
            .add(&backend, vec![path(&dir, "Réunion.wav")], false)
            .unwrap();
        queue.run_next(&backend);
        queue
            .add(&backend, vec![path(&dir, "Réunion.wav")], false)
            .unwrap();
        queue.run_next(&backend);
        let text = std::fs::read_to_string(dir.path().join("Réunion.txt")).unwrap();
        assert!(text.contains("Phrase de synthèse."));
        assert!(dir.path().join("Réunion.srt").is_file());
        // A second run never replaces the first output.
        assert!(dir.path().join("Réunion-2.txt").is_file());
    }
}
