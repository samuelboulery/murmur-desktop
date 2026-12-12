//! klythi: the meetings from the command line, to check a build without a
//! window: `--record-meeting` records both tracks, `--process-meeting`
//! transcribes a recording into the library. Each prints one JSON object and
//! returns the process's exit code (0 ok, 1 failure, 2 bad input).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use klythi_core::Library;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::pipeline::{self, MeetingFacts, TrackAudio};
use super::recorder::{Recording, ME, OTHERS};
use super::voices;
use crate::audio_toolkit::read_wav_samples;
use crate::managers::transcription::{ChunkControl, TranscriptionManager};
use crate::settings::get_settings;

/// Records for `seconds` under `root` (a temporary folder by default) and
/// reports what each track holds.
pub fn record(root: Option<&Path>, seconds: u64, skip_microphone: bool) -> i32 {
    let root = root.map_or_else(
        || std::env::temp_dir().join("klythi-meeting-check"),
        Path::to_path_buf,
    );
    let labels: &[&'static str] = if skip_microphone {
        &[OTHERS]
    } else {
        &[OTHERS, ME]
    };
    let (recording, missing) = match Recording::start_tracks(&root, None, labels) {
        Ok(started) => started,
        Err(e) => {
            eprintln!("error: {e:#}");
            return 1;
        }
    };
    std::thread::sleep(Duration::from_secs(seconds));
    let recorded = match recording.stop() {
        Ok(recorded) => recorded,
        Err(e) => {
            eprintln!("error: {e:#}");
            return 1;
        }
    };
    let tracks: Vec<_> = recorded
        .tracks
        .iter()
        .map(|track| {
            let samples = read_wav_samples(&track.path).unwrap_or_default();
            let peak = samples.iter().fold(0.0f32, |max, s| max.max(s.abs()));
            let loud = samples.iter().filter(|s| s.abs() > 0.01).count();
            json!({
                "label": track.label,
                "path": track.path,
                "seconds": samples.len() as f64 / 16_000.0,
                "peak": peak,
                "loud_seconds": loud as f64 / 16_000.0,
            })
        })
        .collect();
    println!(
        "{}",
        json!({ "dir": recorded.dir, "tracks": tracks, "missing": missing })
    );
    0
}

/// The first WAV of `dir/<track>`.
fn track_file(dir: &Path, label: &str) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(label.to_lowercase()))
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    files.sort();
    files.into_iter().next()
}

struct Quiet;

impl ChunkControl for Quiet {
    fn proceed(&self) -> bool {
        true
    }
    fn progress(&self, _done: usize, _total: usize) {}
}

/// Transcribes the recording in `dir` and saves it to the library.
pub fn process(app: &AppHandle, dir: &Path, model: Option<&str>) -> i32 {
    let files: Vec<(&str, PathBuf)> = [OTHERS, ME]
        .into_iter()
        .filter_map(|label| Some((label, track_file(dir, label)?)))
        .collect();
    if files.is_empty() {
        eprintln!(
            "error: no autres/*.wav or moi/*.wav under {}",
            dir.display()
        );
        return 2;
    }
    let settings = get_settings(app);
    let model = model.map_or(settings.selected_model.clone(), str::to_string);
    let tm = app.state::<Arc<TranscriptionManager>>();
    if let Err(e) = tm.load_model_with_device(&model, None) {
        eprintln!("error: load_model('{model}') failed: {e}");
        return 1;
    }
    let started = Instant::now();
    let audio: Vec<TrackAudio<'_>> = files
        .iter()
        .map(|(label, path)| TrackAudio {
            label,
            path,
            voices: *label == OTHERS,
        })
        .collect();
    // The same voices as the app's queue (`MeetingManager::process`).
    let project_id = uuid::Uuid::new_v4();
    let helper = voices::Helper::find(app);
    let voices_status = match &helper {
        Ok(_) => "separated".to_string(),
        Err(e) => e.to_string(),
    };
    let memory = if settings.klythi.meeting.recognize_voices {
        voices::memory_path(app).ok()
    } else {
        None
    };
    let pass = helper.as_ref().ok().map(|helper| {
        let (alone, guest) = voices::lone_names(&[], OTHERS);
        voices::VoicePass {
            tool: helper,
            memory,
            project: project_id,
            alone,
            guest,
        }
    });
    let transcribed =
        match pipeline::transcribe_tracks(&tm, &audio, |_| Box::new(Quiet), pass.as_ref(), &|_| {})
        {
            Ok(Some(transcribed)) => transcribed,
            Ok(None) => return 1,
            Err(e) => {
                eprintln!("error: {e:#}");
                return 1;
            }
        };
    let spans: Vec<_> = transcribed
        .tracks
        .iter()
        .map(|track| json!({ "label": track.label, "spans": track.segments.len() }))
        .collect();
    let audio_secs = transcribed.audio_secs;
    let voices_problem = transcribed.voices_problem.clone();
    let speakers: std::collections::BTreeSet<String> = transcribed
        .tracks
        .iter()
        .flat_map(|track| track.speakers.iter().flatten().cloned())
        .collect();
    let processing_secs = started.elapsed().as_secs_f64();
    let mut project = pipeline::build_project(
        &MeetingFacts {
            title: "",
            started: Utc::now(),
            source: files.first().map(|(_, path)| path.as_path()),
            template: &settings.meeting_template,
            processing_secs,
        },
        transcribed,
    );
    project.id = project_id;
    let report = json!({
        "id": project.id.to_string(),
        "title": project.title,
        "language": project.language,
        "tracks": spans,
        "segments": project.segments.len(),
        "characters": project.segments.iter().map(|s| s.text.chars().count()).sum::<usize>(),
        "audio_secs": audio_secs,
        "processing_secs": processing_secs,
        "voices": {
            "tool": voices_status,
            "speakers": speakers.len(),
            "problem": voices_problem,
        },
    });
    let saved = crate::portable::app_data_dir(app)
        .map_err(|e| e.to_string())
        .and_then(|data| Library::open(data.join("bibliotheque")).map_err(|e| e.to_string()))
        .and_then(|mut library| library.save(project.clone()).map_err(|e| e.to_string()));
    if let Err(e) = saved {
        eprintln!("error: failed to save the meeting: {e}");
        return 1;
    }
    crate::api::voices::learn_from_project(app, &project);
    println!("{report}");
    0
}
