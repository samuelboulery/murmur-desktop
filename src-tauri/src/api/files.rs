// Filled by workstream L (library, editor, files, exports).

//! Transcription of audio and video files into the library: a queue that
//! runs one file at a time with the transcription model of the dictation, in
//! `FileSettings::language`. Files dropped on the window come from Tauri's
//! drag and drop event (the paths) and go to `queue_files`.
//!
//! Progress: `FileJobsChanged` is the one event of this family, at most four a
//! second while a file is transcribed. A finished file is a project of the
//! library (`FileJobState::Done`), whose `revision` grows as for any save.
//! After it: `FileSettings::auto_cleanup` (`murmur_core::editing::clean`),
//! then `FileSettings::auto_export`.
//!
//! Replaces Handy's `commands::history::transcribe_file`, which put a file in
//! the dictation history: to retire.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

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

/// Adds files to the queue and returns their jobs. One job per file; with
/// `as_tracks`, one job for all of them, each file a track labelled with its
/// name and merged in time order (what the Mac does for several files
/// dropped at once). `InvalidInput` for an empty list, a missing file or an
/// extension outside `FILE_EXTENSIONS` (nothing is queued then);
/// `NoTranscriptionModel`. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn queue_files(paths: Vec<String>, as_tracks: bool) -> ApiResult<Vec<FileJob>> {
    Err(not_implemented("queue_files"))
}

/// The queue, finished jobs included until dismissed.
#[tauri::command]
#[specta::specta]
pub fn list_file_jobs() -> ApiResult<Vec<FileJob>> {
    Err(not_implemented("list_file_jobs"))
}

/// Cancels a waiting or running job; nothing is saved. The next one starts.
/// `NotFound`. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn cancel_file_job(id: String) -> ApiResult<()> {
    Err(not_implemented("cancel_file_job"))
}

/// Removes a finished, cancelled or failed job from the list. `NotFound`;
/// `Busy` for a job still waiting or running. Emits `FileJobsChanged`.
#[tauri::command]
#[specta::specta]
pub fn dismiss_file_job(id: String) -> ApiResult<()> {
    Err(not_implemented("dismiss_file_job"))
}
