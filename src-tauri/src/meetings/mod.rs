//! murmur: meetings. Two tracks recorded, transcribed, merged into one
//! conversation and summarized, kept in the Mac app's library format.

pub mod commands;
pub mod headless;
pub mod pipeline;
pub mod recorder;
pub mod voices;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use log::{error, info, warn};
use murmur_core::recovery::{self, KeptTrack, RecoveryNote};
use murmur_core::summary::Template;
use murmur_core::{Library, MeetingInfo};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use uuid::Uuid;

use crate::api::modes::AppRef;
use crate::api::recording::{self as live, Notebook, NotebookLine};
use crate::api::{ApiError, ApiErrorCode, ApiResult};
use crate::managers::transcription::{ChunkControl, TranscriptionManager};
use crate::settings::get_settings;
use pipeline::{MeetingFacts, TrackAudio};
use recorder::{Recorded, Recording, ME, OTHERS};

/// How often the interface hears about a recording: its clock and levels.
const TICK: Duration = Duration::from_millis(250);
/// How often a meeting's transcription checks whether dictation is done.
const DICTATION_POLL: Duration = Duration::from_millis(200);

/// One track of the meeting being recorded.
#[derive(Clone, Debug, Serialize, Type)]
pub struct TrackStatus {
    pub label: String,
    /// Loudest sample since the last report, 0 to 1.
    pub level: f32,
    /// Whether anything but silence ever came.
    pub heard: bool,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize, Type)]
pub struct RecordingStatus {
    pub title: String,
    pub elapsed_secs: f64,
    pub tracks: Vec<TrackStatus>,
    /// Tracks left out because their device could not open.
    pub missing: Vec<String>,
    /// murmur contract (`api::recording::pause_meeting_recording`): nothing
    /// is written and the clock stands still.
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MeetingStep {
    Waiting,
    /// murmur contract: stopped with `MeetingSettings::process_after_stop`
    /// off, or found after a crash; waits for `process_meeting_job`.
    Pending,
    Transcribing {
        track: String,
        percent: u8,
    },
    /// murmur contract: telling the voices of the others' track apart
    /// (`api::voices`). 0 to 100.
    SeparatingVoices {
        percent: u8,
    },
    Summarizing {
        step: u32,
        total: u32,
    },
    Failed {
        message: String,
    },
}

/// A meeting on its way to the library, or one being summarized again.
#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingJob {
    /// The recording's folder name, or the meeting's id for a new summary.
    pub id: String,
    pub title: String,
    pub step: MeetingStep,
}

/// Everything the interface shows of the meetings that are in motion.
#[derive(Clone, Debug, Serialize, Type, Event)]
pub struct MeetingsState {
    pub recording: Option<RecordingStatus>,
    pub jobs: Vec<MeetingJob>,
    /// Grows each time the library changes: the list is then read again.
    pub revision: u32,
}

struct Active {
    recording: Recording,
    title: String,
    missing: Vec<String>,
    /// The app whose call is recorded; `None`: the whole system.
    app: Option<AppRef>,
    /// Asked with the microphone: a meeting. Without: a transcription
    /// (`preparerReunion`, VueApp.swift).
    microphone: bool,
    notebook: Notebook,
}

/// What to record (`api::recording::MeetingStart`, title trimmed).
#[derive(Clone, Debug, Default)]
pub struct StartRequest {
    pub title: String,
    pub app: Option<AppRef>,
    pub microphone: bool,
}

/// One track of the recording under way, as the pastille reads it.
#[derive(Clone, Debug)]
pub struct LiveTrack {
    pub label: &'static str,
    pub level: f32,
    pub heard: bool,
    pub problem: Option<String>,
    /// Ms after the start (pauses included) of the last sound; 0: none.
    pub last_sound_ms: u64,
}

/// The recording under way, for the pastille and the detection.
#[derive(Clone, Debug)]
pub struct LiveView {
    pub elapsed: Duration,
    /// Time since the start, pauses included: the clock of `last_sound_ms`.
    pub since_start: Duration,
    pub paused: bool,
    pub microphone: bool,
    pub app: Option<AppRef>,
    pub tracks: Vec<LiveTrack>,
    /// The last marker: its position and when it was set.
    pub last_marker: Option<(i64, Instant)>,
}

/// How a job ended, for the pastille (`EtatApp.finReunion`).
#[derive(Clone, Debug, PartialEq)]
pub enum JobOutcome {
    Ready { meeting_id: String, title: String },
    Failed { message: String },
}

enum Work {
    /// A recording to transcribe, from its recovery note. `full`: then
    /// titled and summarized; off for "Transcrire" on the pastille, which
    /// transcribes only, as on the Mac (`transcrirePistes`).
    Process { dir: PathBuf, full: bool },
    /// A meeting of the library to summarize again.
    Summarize { id: Uuid, template: Template },
    /// The voices of a project of the library to tell apart
    /// (`api::voices::separate_voices`).
    Voices { id: Uuid },
}

/// The job that tells the user the voices of a project could not be told
/// apart or recognized: `<project id>` and this. Apart from the project's
/// id, so the project stays open to editing; "Réessayer" separates again.
const VOICES_JOB: &str = "-voix";

#[derive(Default)]
struct Inner {
    recording: Option<Active>,
    queue: VecDeque<(String, Work)>,
    jobs: Vec<MeetingJob>,
}

pub struct MeetingManager {
    app: AppHandle,
    inner: Mutex<Inner>,
    wake: Condvar,
    library: Mutex<Library>,
    recordings: PathBuf,
    revision: AtomicU32,
}

impl MeetingManager {
    /// Opens the library, starts the worker and picks up the meetings a
    /// crash or a quit left untranscribed.
    pub fn new(app: &AppHandle) -> Result<Arc<Self>> {
        let data = crate::portable::app_data_dir(app)?;
        let library = Library::open(data.join("bibliotheque"))
            .map_err(|e| anyhow!("Failed to open the meeting library: {e}"))?;
        for file in library.unreadable() {
            warn!("Unreadable library file {}: {}", file.name, file.error);
        }
        let manager = Arc::new(Self {
            app: app.clone(),
            inner: Mutex::new(Inner::default()),
            wake: Condvar::new(),
            library: Mutex::new(library),
            recordings: data.join("enregistrements"),
            revision: AtomicU32::new(0),
        });
        let worker = Arc::clone(&manager);
        thread::Builder::new()
            .name("meetings".into())
            .spawn(move || worker.run())?;
        manager.resume_interrupted();
        live::spawn_watch(app.clone());
        Ok(manager)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn library(&self) -> MutexGuard<'_, Library> {
        self.library.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn recordings_dir(&self) -> &Path {
        &self.recordings
    }

    /// The library changed: the interface reads its list again.
    pub fn touch_library(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.emit();
    }

    pub fn state(&self) -> MeetingsState {
        let inner = self.lock();
        let recording = inner.recording.as_ref().map(|active| RecordingStatus {
            title: active.title.clone(),
            elapsed_secs: active.recording.elapsed().as_secs_f64(),
            tracks: active
                .recording
                .meters()
                .map(|(label, meter)| TrackStatus {
                    label: label.to_string(),
                    level: meter.take_peak(),
                    heard: meter.heard(),
                    problem: meter.problem(),
                })
                .collect(),
            paused: active.recording.is_paused(),
            missing: active.missing.clone(),
        });
        MeetingsState {
            recording,
            jobs: inner.jobs.clone(),
            revision: self.revision.load(Ordering::Relaxed),
        }
    }

    fn emit(&self) {
        if let Err(e) = self.state().emit(&self.app) {
            error!("Failed to emit the meetings' state: {e}");
        }
    }

    fn set_step(&self, id: &str, step: MeetingStep) {
        {
            let mut inner = self.lock();
            let Some(job) = inner.jobs.iter_mut().find(|job| job.id == id) else {
                return;
            };
            if job.step == step {
                return;
            }
            job.step = step;
        }
        self.emit();
    }

    fn set_title(&self, id: &str, title: &str) {
        if let Some(job) = self.lock().jobs.iter_mut().find(|job| job.id == id) {
            job.title = title.to_string();
        }
    }

    fn finish_job(&self, id: &str) {
        self.lock().jobs.retain(|job| job.id != id);
        self.emit();
    }

    fn enqueue(&self, id: String, title: String, work: Work) {
        {
            let mut inner = self.lock();
            inner.jobs.retain(|job| job.id != id);
            inner.jobs.push(MeetingJob {
                id: id.clone(),
                title,
                step: MeetingStep::Waiting,
            });
            inner.queue.push_back((id, work));
        }
        self.wake.notify_all();
        self.emit();
    }

    /* ---------- recording ---------- */

    /// The jobs in motion.
    pub fn jobs(&self) -> Vec<MeetingJob> {
        self.lock().jobs.clone()
    }

    /// Whether a meeting is being recorded.
    pub fn is_recording(&self) -> bool {
        self.lock().recording.is_some()
    }

    /// The recording under way, without touching the levels the interface
    /// reads (`MeetingsState`).
    pub fn live(&self) -> Option<LiveView> {
        let inner = self.lock();
        let active = inner.recording.as_ref()?;
        Some(LiveView {
            elapsed: active.recording.elapsed(),
            since_start: active.recording.since_start(),
            paused: active.recording.is_paused(),
            microphone: active.microphone,
            app: active.app.clone(),
            tracks: active
                .recording
                .meters()
                .map(|(label, meter)| LiveTrack {
                    label,
                    level: meter.level(),
                    heard: meter.heard(),
                    problem: meter.problem(),
                    last_sound_ms: meter.last_sound_ms(),
                })
                .collect(),
            last_marker: active.notebook.last_marker(),
        })
    }

    /// Starts recording, from the old screen: both tracks, the whole system.
    pub fn start(self: &Arc<Self>, title: String) -> Result<()> {
        self.start_meeting(StartRequest {
            title,
            app: None,
            microphone: true,
        })
        .map_err(|e| anyhow!(e.message))
    }

    /// Starts recording. The recovery note is written at once, so a crash
    /// leaves a meeting the next launch transcribes. Refused while one
    /// records or a stopped one waits to be transcribed (the Mac's
    /// `accepterReunion`: "rien n'est écrasé").
    pub fn start_meeting(self: &Arc<Self>, request: StartRequest) -> ApiResult<()> {
        self.check_free()?;
        let device = get_settings(&self.app).selected_microphone;
        let (recording, missing) = Recording::start(&self.recordings, device, request.microphone)
            .map_err(|e| {
            error!("The meeting could not start: {e:#}");
            ApiError::new(ApiErrorCode::Io, format!("{e:#}"))
        })?;
        let active = Active {
            recording,
            title: request.title.trim().to_string(),
            missing,
            app: request.app,
            microphone: request.microphone,
            notebook: Notebook::default(),
        };
        if let Err(e) = keep_active_note(&active) {
            warn!("The meeting has no recovery note: {e:#}");
        }
        {
            let mut inner = self.lock();
            if inner.recording.is_some() {
                // Two starts raced; the first one records.
                drop(inner);
                let _ = active.recording.stop();
                return Err(busy("A meeting is already being recorded"));
            }
            inner.recording = Some(active);
        }
        let ticker = Arc::clone(self);
        thread::Builder::new()
            .name("meeting-clock".into())
            .spawn(move || {
                while ticker.lock().recording.is_some() {
                    ticker.emit();
                    thread::sleep(TICK);
                }
            })
            .map_err(|e| ApiError::new(ApiErrorCode::Internal, e.to_string()))?;
        self.emit();
        live::on_started(&self.app);
        Ok(())
    }

    fn check_free(&self) -> ApiResult<()> {
        let inner = self.lock();
        if inner.recording.is_some() {
            return Err(busy("A meeting is already being recorded"));
        }
        if inner
            .jobs
            .iter()
            .any(|job| job.step == MeetingStep::Pending)
        {
            return Err(busy("A stopped recording waits to be transcribed"));
        }
        Ok(())
    }

    /// Runs `f` on the recording under way; `InvalidInput` without one.
    fn with_active<T>(&self, f: impl FnOnce(&mut Active) -> ApiResult<T>) -> ApiResult<T> {
        let mut inner = self.lock();
        let active = inner
            .recording
            .as_mut()
            .ok_or_else(|| invalid("No meeting is being recorded"))?;
        f(active)
    }

    /// `basculerPause`: stops writing both tracks, the clock stands still.
    pub fn pause(&self) -> ApiResult<()> {
        self.with_active(|active| {
            if active.recording.pause() {
                Ok(())
            } else {
                Err(invalid("The recording is already paused"))
            }
        })?;
        self.emit();
        Ok(())
    }

    pub fn resume(&self) -> ApiResult<()> {
        self.with_active(|active| {
            if active.recording.resume() {
                Ok(())
            } else {
                Err(invalid("The recording is not paused"))
            }
        })?;
        self.emit();
        Ok(())
    }

    /// `poserRepere`: a marker at the recorded time, refused while paused.
    /// Kept in the recovery note at once.
    pub fn add_marker(&self) -> ApiResult<NotebookLine> {
        self.with_active(|active| {
            if active.recording.is_paused() {
                return Err(invalid("The recording is paused"));
            }
            let ms = active.recording.elapsed().as_millis() as i64;
            let line = active.notebook.mark(ms, Instant::now());
            keep_or_warn(active);
            Ok(line)
        })
    }

    /// `noter`: a note at the recorded time, pause included. Kept in the
    /// recovery note at once.
    pub fn add_note(&self, text: &str) -> ApiResult<NotebookLine> {
        self.with_active(|active| {
            let ms = active.recording.elapsed().as_millis() as i64;
            let line = active.notebook.note(ms, text)?;
            keep_or_warn(active);
            Ok(line)
        })
    }

    /// The notebook of the recording under way; empty without one.
    pub fn notebook(&self) -> Vec<NotebookLine> {
        self.lock()
            .recording
            .as_ref()
            .map(|active| active.notebook.lines())
            .unwrap_or_default()
    }

    /// Stops the recording, then queues its transcription, or leaves it
    /// waiting (`MeetingStep::Pending`) when `process_after_stop` is off.
    pub fn stop(&self) -> Result<()> {
        let Some(active) = self.lock().recording.take() else {
            return Err(anyhow!("No meeting is being recorded"));
        };
        self.emit();
        let outcome = self.finish_recording(active);
        if let Err(e) = &outcome {
            live::on_stop_failed(&self.app, &format!("{e:#}"));
        }
        outcome
    }

    fn finish_recording(&self, active: Active) -> Result<()> {
        let Active {
            recording,
            title,
            microphone,
            notebook,
            app,
            ..
        } = active;
        let Recorded {
            dir,
            started_at,
            tracks,
        } = recording.stop()?;
        if tracks.is_empty() {
            let _ = recovery::remove(&dir);
            return Err(anyhow!("Nothing was recorded"));
        }
        let paths: Vec<PathBuf> = tracks.into_iter().map(|track| track.path).collect();
        // Only the tracks that hold audio are left to transcribe.
        keep_note(
            &dir,
            &title,
            started_at.with_timezone(&Utc),
            &paths,
            &notebook,
            microphone,
            app.as_ref(),
        )?;
        let id = job_id(&dir);
        if get_settings(&self.app).murmur.meeting.process_after_stop {
            self.enqueue(id.clone(), title, Work::Process { dir, full: true });
            live::on_stopped(&self.app, &id, false);
        } else {
            self.park(id.clone(), title);
            live::on_stopped(&self.app, &id, true);
        }
        Ok(())
    }

    /// A job that waits for `process_meeting_job`.
    fn park(&self, id: String, title: String) {
        {
            let mut inner = self.lock();
            inner.jobs.retain(|job| job.id != id);
            inner.jobs.push(MeetingJob {
                id,
                title,
                step: MeetingStep::Pending,
            });
        }
        self.emit();
    }

    /// "Transcrire" on the pastille: a waiting job is transcribed, without
    /// title nor summary, as on the Mac (`transcrirePistes`).
    pub fn process_pending(&self, id: &str) -> ApiResult<()> {
        let job = self
            .lock()
            .jobs
            .iter()
            .find(|job| job.id == id && job.step == MeetingStep::Pending)
            .cloned()
            .ok_or_else(|| ApiError::new(ApiErrorCode::NotFound, format!("No waiting job {id}")))?;
        let dir = self.recordings.join(&job.id);
        if !dir.join(recovery::FILE_NAME).is_file() {
            return Err(ApiError::new(
                ApiErrorCode::NotFound,
                "This recording has nothing left to transcribe",
            ));
        }
        self.enqueue(job.id, job.title, Work::Process { dir, full: false });
        Ok(())
    }

    /// Closes a recording when the app quits: the note left behind makes the
    /// next launch transcribe it.
    pub fn close(&self) {
        let Some(active) = self.lock().recording.take() else {
            return;
        };
        let Active {
            recording,
            title,
            microphone,
            notebook,
            app,
            ..
        } = active;
        match recording.stop() {
            Ok(Recorded {
                dir,
                started_at,
                tracks,
            }) => {
                let paths: Vec<PathBuf> = tracks.into_iter().map(|track| track.path).collect();
                let kept = if paths.is_empty() {
                    recovery::remove(&dir).map_err(|e| anyhow!("{e}"))
                } else {
                    keep_note(
                        &dir,
                        &title,
                        started_at.with_timezone(&Utc),
                        &paths,
                        &notebook,
                        microphone,
                        app.as_ref(),
                    )
                };
                if let Err(e) = kept {
                    warn!("The meeting's recovery note was not updated: {e:#}");
                }
            }
            Err(e) => warn!("The meeting did not close cleanly: {e:#}"),
        }
    }

    /* ---------- work ---------- */

    fn resume_interrupted(&self) {
        let found = match recovery::read_all(&self.recordings) {
            Ok(found) => found,
            Err(e) => {
                warn!("Interrupted meetings could not be listed: {e}");
                return;
            }
        };
        for discarded in &found.discarded {
            warn!(
                "A meeting's recovery note was dropped ({}): {}",
                discarded.note.display(),
                discarded.reason
            );
        }
        // Without `process_after_stop` they wait for "Transcrire"; the
        // pastille offers the latest (`reprendreReunions`).
        let process = get_settings(&self.app).murmur.meeting.process_after_stop;
        let mut latest = None;
        for found in found.recoveries {
            info!("Picking up the meeting in {}", found.dir.display());
            let id = job_id(&found.dir);
            if process {
                self.enqueue(
                    id,
                    found.note.title,
                    Work::Process {
                        dir: found.dir,
                        full: true,
                    },
                );
            } else {
                self.park(id.clone(), found.note.title);
                latest = Some(id);
            }
        }
        if let Some(id) = latest {
            live::on_stopped(&self.app, &id, true);
        }
    }

    /// Transcribes again a recording whose job failed; for the job of a
    /// separation, separates again.
    pub fn retry(&self, id: &str) -> Result<()> {
        if let Some(project) = id
            .strip_suffix(VOICES_JOB)
            .and_then(|p| Uuid::parse_str(p).ok())
        {
            self.finish_job(id);
            return self.queue_voices(project).map_err(|e| anyhow!(e.message));
        }
        let dir = self.recordings.join(id);
        if !dir.join(recovery::FILE_NAME).is_file() {
            return Err(anyhow!("This recording has nothing left to transcribe"));
        }
        let title = self
            .lock()
            .jobs
            .iter()
            .find(|job| job.id == id)
            .map(|job| job.title.clone())
            .unwrap_or_default();
        self.enqueue(id.to_string(), title, Work::Process { dir, full: true });
        Ok(())
    }

    /// Forgets a failed or waiting job. Its audio stays on disk; its note goes, so the
    /// next launch does not try it again.
    pub fn dismiss(&self, id: &str) {
        let failed = self.lock().jobs.iter().any(|job| {
            job.id == id && matches!(job.step, MeetingStep::Failed { .. } | MeetingStep::Pending)
        });
        if !failed {
            return;
        }
        let dir = self.recordings.join(id);
        if dir.join(recovery::FILE_NAME).is_file() {
            if let Err(e) = recovery::remove(&dir) {
                warn!("A recovery note could not be removed: {e}");
            }
        }
        self.finish_job(id);
    }

    /// Queues a new summary of a meeting already in the library.
    pub fn summarize_again(&self, id: Uuid, template: Template) -> Result<()> {
        let title = self
            .library()
            .get(id)
            .map(|project| project.title.clone())
            .ok_or_else(|| anyhow!("This meeting is no longer in the library"))?;
        self.enqueue(id.to_string(), title, Work::Summarize { id, template });
        Ok(())
    }

    /// Queues the separation of a project's voices. `NotFound`; `Busy` when
    /// it is in the queue; `MissingTool`, `MissingModel`; `Io` when its audio
    /// is gone.
    pub fn queue_voices(&self, id: Uuid) -> ApiResult<()> {
        let (title, audio) = {
            let library = self.library();
            let project = library
                .get(id)
                .ok_or_else(|| ApiError::new(ApiErrorCode::NotFound, format!("No project {id}")))?;
            (project.title.clone(), voices::audio_of(project))
        };
        let key = id.to_string();
        if self
            .lock()
            .jobs
            .iter()
            .any(|job| job.id.eq_ignore_ascii_case(&key))
        {
            return Err(busy("This project is already being processed"));
        }
        voices::Helper::find(&self.app)?;
        audio?;
        self.finish_job(&format!("{key}{VOICES_JOB}"));
        self.enqueue(key, title, Work::Voices { id });
        Ok(())
    }

    /// "Distinguer les voix" on a project of the library, undone by the
    /// editor's undo (`api::library::replace_segments`).
    fn separate(&self, job: &str, id: Uuid) -> Result<()> {
        let project = self
            .library()
            .get(id)
            .cloned()
            .ok_or_else(|| anyhow!("This project is no longer in the library"))?;
        let helper = voices::Helper::find(&self.app)?;
        let wav = voices::ToolWav::prepare(&voices::audio_of(&project)?)?;
        let (alone, guest) = match &project.meeting {
            Some(meeting) => voices::lone_names(&meeting.guests, OTHERS),
            // A file: no lone name, as `distinguerVoix` (VueFichiers.swift).
            None => (None, None),
        };
        let pass = voices::VoicePass {
            tool: &helper,
            memory: self.voices_memory(),
            project: id,
            alone,
            guest,
        };
        let (segments, problem) =
            voices::separated_segments(&pass, wav.path(), &project, &|percent| {
                self.set_step(job, MeetingStep::SeparatingVoices { percent })
            })?;
        drop(wav);
        crate::api::library::replace_segments(&self.app, &id.to_string(), segments)
            .map_err(|e| anyhow!(e.message))?;
        if let Some(problem) = problem {
            self.voices_problem(id, problem);
        }
        Ok(())
    }

    /// `voix.empreintes` when `MeetingSettings::recognize_voices` is on.
    fn voices_memory(&self) -> Option<PathBuf> {
        if !get_settings(&self.app).murmur.meeting.recognize_voices {
            return None;
        }
        match voices::memory_path(&self.app) {
            Ok(path) => Some(path),
            Err(e) => {
                warn!("Voices not recognized: {e}");
                None
            }
        }
    }

    /// Tells the user, as a failed job of its own, that the voices of a
    /// project were not told apart or not recognized; the project itself
    /// is kept (`erreurTraitement`, VueFichiers.swift).
    fn voices_problem(&self, project: Uuid, message: String) {
        let title = self
            .library()
            .get(project)
            .map(|p| p.title.clone())
            .unwrap_or_default();
        let id = format!("{project}{VOICES_JOB}");
        {
            let mut inner = self.lock();
            inner.jobs.retain(|job| job.id != id);
            inner.jobs.push(MeetingJob {
                id,
                title,
                step: MeetingStep::Failed { message },
            });
        }
        self.emit();
    }

    fn run(self: Arc<Self>) {
        loop {
            let (id, work) = {
                let mut inner = self.lock();
                loop {
                    if let Some(next) = inner.queue.pop_front() {
                        break next;
                    }
                    inner = self.wake.wait(inner).unwrap_or_else(|e| e.into_inner());
                }
            };
            let outcome = match work {
                Work::Process { dir, full } => self.process(&id, &dir, full).map(Some),
                Work::Summarize {
                    id: meeting,
                    template,
                } => self.summarize(&id, meeting, template, false).map(|()| None),
                Work::Voices { id: project } => match self.separate(&id, project) {
                    Ok(()) => Ok(None),
                    Err(e) => {
                        // Told under its own id: a failed job on the
                        // project's would keep it from being opened.
                        error!("Voices of project {id} not told apart: {e:#}");
                        self.finish_job(&id);
                        self.voices_problem(project, format!("{e:#}"));
                        continue;
                    }
                },
            };
            match outcome {
                Ok(done) => {
                    self.finish_job(&id);
                    if let Some(done) = done {
                        live::on_job_done(&self.app, &id, done);
                    }
                }
                Err(e) => {
                    error!("Meeting job {id} failed: {e:#}");
                    let message = format!("{e:#}");
                    self.set_step(
                        &id,
                        MeetingStep::Failed {
                            message: message.clone(),
                        },
                    );
                    live::on_job_done(&self.app, &id, JobOutcome::Failed { message });
                }
            }
        }
    }

    /// A recording becomes a project of the library: a meeting when it was
    /// recorded with the microphone, a transcription otherwise. With `full`,
    /// a meeting then gets its summary (and its title).
    fn process(&self, job: &str, dir: &Path, full: bool) -> Result<JobOutcome> {
        let started = Instant::now();
        let found = recovery::read_all(&self.recordings)
            .map_err(|e| anyhow!("{e}"))?
            .recoveries
            .into_iter()
            .find(|found| found.dir == dir)
            .ok_or_else(|| anyhow!("The recording's tracks are missing or empty"))?;
        let tm = self
            .app
            .try_state::<Arc<TranscriptionManager>>()
            .ok_or_else(|| anyhow!("The transcription engine is not ready"))?;
        let audio: Vec<TrackAudio<'_>> = found
            .tracks
            .iter()
            .map(|track| TrackAudio {
                label: &track.label,
                path: &track.path,
                voices: track.voice && track.label != ME,
            })
            .collect();
        // Without the helper or its models, transcribed without voices, as
        // on the Mac (`Locuteurs.indisponibilite`).
        let project_id = Uuid::new_v4();
        let helper = voices::Helper::find(&self.app)
            .map_err(|e| info!("The meeting's voices are not told apart: {e}"))
            .ok();
        let guests = found
            .note
            .meeting
            .as_ref()
            .map_or(&[][..], |m| &m.guests[..]);
        let pass = helper.as_ref().map(|helper| {
            let (alone, guest) = voices::lone_names(guests, OTHERS);
            voices::VoicePass {
                tool: helper,
                memory: self.voices_memory(),
                project: project_id,
                alone,
                guest,
            }
        });
        let transcribed = pipeline::transcribe_tracks(
            &tm,
            &audio,
            |label| {
                Box::new(TrackControl {
                    manager: self,
                    job,
                    track: label.to_string(),
                })
            },
            pass.as_ref(),
            &|percent| self.set_step(job, MeetingStep::SeparatingVoices { percent }),
        )?
        .ok_or_else(|| anyhow!("The transcription was stopped"))?;
        let voices_problem = transcribed.voices_problem.clone();

        let settings = get_settings(&self.app);
        let meeting_start = found
            .note
            .meeting
            .as_ref()
            .map_or_else(Utc::now, |meeting| meeting.start);
        let mut project = pipeline::build_project(
            &MeetingFacts {
                title: &found.note.title,
                started: meeting_start,
                source: found.tracks.first().map(|track| track.path.as_path()),
                template: &settings.meeting_template,
                processing_secs: started.elapsed().as_secs_f64(),
            },
            transcribed,
        );
        // The voices were noted under this id (`voiceprints::Store::note`).
        project.id = project_id;
        project.notes = found.note.notes.clone();
        // Markers and notes make the segment spoken there a favorite
        // (`Edition.marquer`, VueFichiers.swift).
        let marks = favorite_marks(&found.note);
        project.segments = murmur_core::editing::mark(&project.segments, &marks);
        let detailed: Vec<_> = project.detailed.iter().map(|d| d.segment.clone()).collect();
        for (detailed, marked) in project
            .detailed
            .iter_mut()
            .zip(murmur_core::editing::mark(&detailed, &marks))
        {
            detailed.segment.favorite = marked.favorite;
        }
        let is_meeting = found.note.meeting.is_some();
        match (project.meeting.as_mut(), found.note.meeting.as_ref()) {
            (Some(meeting), Some(noted)) => meeting.app = noted.app.clone(),
            // Recorded without the microphone: a transcription.
            _ => project.meeting = None,
        }
        let id = project.id;
        self.set_title(job, &project.title);
        self.library()
            .save(project.clone())
            .map_err(|e| anyhow!("Failed to save the meeting: {e}"))?;
        // A lone guest's voice is learned at the first save
        // (`Voix::sure`, Empreintes.swift).
        crate::api::voices::learn_from_project(&self.app, &project);
        if let Some(problem) = voices_problem {
            self.voices_problem(id, problem);
        }
        // The transcript is safe: a failed summary must not transcribe again.
        if let Err(e) = recovery::remove(dir) {
            warn!("A recovery note could not be removed: {e}");
        }
        self.touch_library();

        let named = !found.note.title.trim().is_empty();
        let can_summarize = crate::api::text_model::usable(&self.app);
        if full && is_meeting {
            if settings.meeting_auto_summary && can_summarize {
                let template =
                    Template::parse(&settings.meeting_template).unwrap_or(Template::Decisions);
                self.summarize(job, id, template, !named)?;
            } else {
                self.write_report(id);
            }
        }
        let title = self
            .library()
            .get(id)
            .map(|project| project.title.clone())
            .unwrap_or_default();
        Ok(JobOutcome::Ready {
            meeting_id: id.to_string(),
            title,
        })
    }

    fn summarize(&self, job: &str, id: Uuid, template: Template, name_it: bool) -> Result<()> {
        let mut project = self
            .library()
            .get(id)
            .cloned()
            .ok_or_else(|| anyhow!("This meeting is no longer in the library"))?;
        self.set_step(job, MeetingStep::Summarizing { step: 0, total: 1 });
        pipeline::summarize(&self.app, &mut project, template, name_it, |step, total| {
            self.set_step(
                job,
                MeetingStep::Summarizing {
                    step: step as u32,
                    total: total as u32,
                },
            )
        })?;
        let title = project.title.clone();
        {
            let mut library = self.library();
            library
                .save(project)
                .map_err(|e| anyhow!("Failed to save the summary: {e}"))?;
            // `save` keeps the stored title; the model's name is a rename.
            if name_it {
                library
                    .rename(id, &title)
                    .map_err(|e| anyhow!("Failed to name the meeting: {e}"))?;
            }
        }
        self.touch_library();
        self.write_report(id);
        Ok(())
    }

    /// The meeting's Markdown report, when a folder is chosen. Never
    /// overwrites: a second report of the same meeting gets a new name.
    fn write_report(&self, id: Uuid) {
        let Some(dir) = get_settings(&self.app)
            .meeting_notes_dir
            .filter(|dir| !dir.trim().is_empty())
        else {
            return;
        };
        let Some(project) = self.library().get(id).cloned() else {
            return;
        };
        let info = project
            .meeting
            .clone()
            .unwrap_or_else(|| MeetingInfo::new(project.created));
        match murmur_core::export::write_meeting_markdown(
            &project,
            &project.title,
            &info,
            Path::new(&dir),
            &chrono::Local,
        ) {
            Ok(path) => info!("Meeting report written to {}", path.display()),
            Err(e) => warn!("The meeting report could not be written: {e}"),
        }
    }
}

/// A recording's folder name: what its job is known by.
fn job_id(dir: &Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn busy(message: &str) -> ApiError {
    ApiError::new(ApiErrorCode::Busy, message)
}

fn invalid(message: &str) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

/// The note of the recording under way, with its notebook so far: a crash
/// keeps the markers and notes (`RepriseReunion`, Reprise.swift).
fn keep_active_note(active: &Active) -> Result<()> {
    let tracks: Vec<PathBuf> = active.recording.track_paths().collect();
    keep_note(
        active.recording.dir(),
        &active.title,
        active.recording.started_at().with_timezone(&Utc),
        &tracks,
        &active.notebook,
        active.microphone,
        active.app.as_ref(),
    )
}

fn keep_or_warn(active: &Active) {
    if let Err(e) = keep_active_note(active) {
        warn!("The notebook was not kept in the recovery note: {e:#}");
    }
}

/// The positions that become favorites: every marker and every note.
fn favorite_marks(note: &RecoveryNote) -> Vec<i64> {
    let mut marks = note.marks.clone();
    if let Some(notes) = &note.notes {
        marks.extend(
            murmur_core::notes::parse(notes)
                .into_iter()
                .filter_map(|n| n.ms),
        );
    }
    marks.sort_unstable();
    marks
}

/// Writes the note the next launch transcribes a recording from. Without
/// the microphone it is no meeting: no `meeting` in the note.
fn keep_note(
    dir: &Path,
    title: &str,
    started: DateTime<Utc>,
    tracks: &[PathBuf],
    notebook: &Notebook,
    microphone: bool,
    app: Option<&AppRef>,
) -> Result<()> {
    let tracks = tracks
        .iter()
        .map(|path| {
            let relative = recovery::relative_track_path(path)
                .ok_or_else(|| anyhow!("Unexpected track path {}", path.display()))?;
            let label = if relative.starts_with("autres/") {
                OTHERS
            } else {
                ME
            };
            Ok(KeptTrack {
                label: label.to_string(),
                path: relative,
                voice: label == OTHERS,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let note = RecoveryNote {
        title: title.to_string(),
        tracks,
        marks: notebook.marks().to_vec(),
        notes: notebook.notes_text(),
        meeting: microphone.then(|| MeetingInfo {
            app: app.map(|app| app.name.clone()),
            ..MeetingInfo::new(started)
        }),
    };
    recovery::keep(dir, &note).map_err(|e| anyhow!("{e}"))
}

/// One track's transcription, as the worker follows it. Dictation goes
/// first: the engine serves one of them at a time.
struct TrackControl<'a> {
    manager: &'a MeetingManager,
    job: &'a str,
    track: String,
}

impl ChunkControl for TrackControl<'_> {
    fn proceed(&self) -> bool {
        while crate::tray::dictation_in_progress(&self.manager.app) {
            thread::sleep(DICTATION_POLL);
        }
        true
    }

    fn progress(&self, done: usize, total: usize) {
        self.manager.set_step(
            self.job,
            MeetingStep::Transcribing {
                track: self.track.clone(),
                percent: (done * 100 / total.max(1)).min(100) as u8,
            },
        );
    }
}
