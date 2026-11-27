//! murmur: meetings. Two tracks recorded, transcribed, merged into one
//! conversation and summarized, kept in the Mac app's library format.

pub mod commands;
pub mod headless;
pub mod pipeline;
pub mod recorder;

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

use crate::managers::transcription::{ChunkControl, TranscriptionManager};
use crate::settings::get_settings;
use pipeline::{MeetingFacts, TrackAudio};
use recorder::{Recorded, Recording, OTHERS};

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
    /// is written and the clock stands still. Always false until R fills it.
    pub paused: bool,
}

// `Pending` and `SeparatingVoices` are built once R and P fill their stubs.
#[allow(dead_code)]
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
}

enum Work {
    /// A recording to transcribe, from its recovery note.
    Process { dir: PathBuf },
    /// A meeting of the library to summarize again.
    Summarize { id: Uuid, template: Template },
}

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
            paused: false,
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

    /// Starts recording both tracks. The recovery note is written at once,
    /// so a crash leaves a meeting the next launch transcribes.
    pub fn start(self: &Arc<Self>, title: String) -> Result<()> {
        if self.lock().recording.is_some() {
            return Err(anyhow!("A meeting is already being recorded"));
        }
        let microphone = get_settings(&self.app).selected_microphone;
        let (recording, missing) = Recording::start(&self.recordings, microphone)?;
        let title = title.trim().to_string();
        let started = recording.started_at().with_timezone(&Utc);
        let tracks: Vec<PathBuf> = recording.track_paths().collect();
        if let Err(e) = keep_note(recording.dir(), &title, started, &tracks) {
            warn!("The meeting has no recovery note: {e:#}");
        }
        {
            let mut inner = self.lock();
            if inner.recording.is_some() {
                // Two starts raced; the first one records.
                drop(inner);
                let _ = recording.stop();
                return Err(anyhow!("A meeting is already being recorded"));
            }
            inner.recording = Some(Active {
                recording,
                title,
                missing,
            });
        }
        let ticker = Arc::clone(self);
        thread::Builder::new()
            .name("meeting-clock".into())
            .spawn(move || {
                while ticker.lock().recording.is_some() {
                    ticker.emit();
                    thread::sleep(TICK);
                }
            })?;
        self.emit();
        Ok(())
    }

    /// Stops the recording and queues its transcription.
    pub fn stop(&self) -> Result<()> {
        let Some(active) = self.lock().recording.take() else {
            return Err(anyhow!("No meeting is being recorded"));
        };
        self.emit();
        let Recorded {
            dir,
            started_at,
            tracks,
        } = active.recording.stop()?;
        if tracks.is_empty() {
            let _ = recovery::remove(&dir);
            return Err(anyhow!("Nothing was recorded"));
        }
        let paths: Vec<PathBuf> = tracks.into_iter().map(|track| track.path).collect();
        // Only the tracks that hold audio are left to transcribe.
        keep_note(&dir, &active.title, started_at.with_timezone(&Utc), &paths)?;
        self.enqueue(job_id(&dir), active.title, Work::Process { dir });
        Ok(())
    }

    /// Closes a recording when the app quits: the note left behind makes the
    /// next launch transcribe it.
    pub fn close(&self) {
        if let Some(active) = self.lock().recording.take() {
            if let Err(e) = active.recording.stop() {
                warn!("The meeting did not close cleanly: {e:#}");
            }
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
        for found in found.recoveries {
            info!("Picking up the meeting in {}", found.dir.display());
            self.enqueue(
                job_id(&found.dir),
                found.note.title,
                Work::Process { dir: found.dir },
            );
        }
    }

    /// Transcribes again a recording whose job failed.
    pub fn retry(&self, id: &str) -> Result<()> {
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
        self.enqueue(id.to_string(), title, Work::Process { dir });
        Ok(())
    }

    /// Forgets a failed job. Its audio stays on disk; its note goes, so the
    /// next launch does not try it again.
    pub fn dismiss(&self, id: &str) {
        let failed = self
            .lock()
            .jobs
            .iter()
            .any(|job| job.id == id && matches!(job.step, MeetingStep::Failed { .. }));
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
                Work::Process { dir } => self.process(&id, &dir),
                Work::Summarize {
                    id: meeting,
                    template,
                } => self.summarize(&id, meeting, template, false),
            };
            match outcome {
                Ok(()) => self.finish_job(&id),
                Err(e) => {
                    error!("Meeting job {id} failed: {e:#}");
                    self.set_step(
                        &id,
                        MeetingStep::Failed {
                            message: format!("{e:#}"),
                        },
                    );
                }
            }
        }
    }

    /// A recording becomes a meeting of the library, then gets its summary.
    fn process(&self, job: &str, dir: &Path) -> Result<()> {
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
            })
            .collect();
        let transcribed = pipeline::transcribe_tracks(&tm, &audio, |label| {
            Box::new(TrackControl {
                manager: self,
                job,
                track: label.to_string(),
            })
        })?
        .ok_or_else(|| anyhow!("The transcription was stopped"))?;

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
        project.notes = found.note.notes.clone();
        let id = project.id;
        self.set_title(job, &project.title);
        self.library()
            .save(project)
            .map_err(|e| anyhow!("Failed to save the meeting: {e}"))?;
        // The transcript is safe: a failed summary must not transcribe again.
        if let Err(e) = recovery::remove(dir) {
            warn!("A recovery note could not be removed: {e}");
        }
        self.touch_library();

        let named = !found.note.title.trim().is_empty();
        let can_summarize = pipeline::TextModel::from_settings(&settings).is_some();
        if settings.meeting_auto_summary && can_summarize {
            let template =
                Template::parse(&settings.meeting_template).unwrap_or(Template::Decisions);
            self.summarize(job, id, template, !named)?;
        } else {
            self.write_report(id);
        }
        Ok(())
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

/// Writes the note the next launch transcribes a recording from.
fn keep_note(dir: &Path, title: &str, started: DateTime<Utc>, tracks: &[PathBuf]) -> Result<()> {
    let tracks = tracks
        .iter()
        .map(|path| {
            let relative = recovery::relative_track_path(path)
                .ok_or_else(|| anyhow!("Unexpected track path {}", path.display()))?;
            let label = if relative.starts_with("autres/") {
                recorder::OTHERS
            } else {
                recorder::ME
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
        marks: Vec::new(),
        notes: None,
        meeting: Some(MeetingInfo::new(started)),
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
