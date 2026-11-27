// Filled by workstream R (recording, pause, markers, notebook, meeting detection, pastille).

//! The meeting being recorded: pause, markers, the notebook, the floating
//! bar (window `pastille`) and the detection of a call.
//!
//! Already there and kept (`meetings::commands`): `get_meetings_state`,
//! `start_meeting_recording`, `stop_meeting_recording`, `retry_meeting_job`,
//! `dismiss_meeting_job`, `open_meeting_recordings_folder`, and the
//! `MeetingsState` event, which stays the one progress event of a meeting
//! (recording clock and levels, then each job's `MeetingStep`). This contract
//! adds `RecordingStatus::paused`, `MeetingStep::Pending` and
//! `MeetingStep::SeparatingVoices` to it.
//!
//! Detection, as on the Mac (`DetecteurReunion`): every
//! `DETECTION_POLL_SECS`, `platform::mic_users()` is read; a call app
//! (`CALL_APPS`) or a browser that holds the microphone while nothing is
//! being recorded is proposed once, for `PROPOSAL_SECS`. When the recorded
//! app lets go of the microphone, the end is proposed with a countdown of
//! `END_COUNTDOWN_SECS`, cancelled if the others' track hears sound again.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::modes::AppRef;
use super::{not_implemented, ApiResult};
use crate::meetings::MeetingStep;

pub const DETECTION_POLL_SECS: u64 = 5;
pub const PROPOSAL_SECS: u64 = 30;
pub const END_COUNTDOWN_SECS: u64 = 60;
/// How long the pastille confirms a marker.
pub const MARKER_FLASH_MS: u64 = 2_500;
/// How long the pastille reminds to tell the participants, at the start.
pub const CONSENT_REMINDER_SECS: u64 = 8;
/// A track never heard after this long is reported silent.
pub const SILENT_TRACK_SECS: u64 = 20;
/// How long `Failed` and `ToTranscribe` stay on the pastille. `Ready` stays
/// until clicked.
pub const ANNOUNCE_SECS: u64 = 10;

/// Call apps whose microphone use proposes a recording: `AppRef::id` values
/// on Windows. Browsers are matched apart (a call in a tab).
pub const CALL_APPS: &[&str] = &[
    "zoom.exe",
    "ms-teams.exe",
    "teams.exe",
    "webex.exe",
    "ciscocollabhost.exe",
    "discord.exe",
    "slack.exe",
    "skype.exe",
    "whatsapp.exe",
    "whatsapp.root.exe",
];
pub const BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "arc.exe",
    "opera.exe",
    "vivaldi.exe",
];

/// Where the pastille sits. The Mac's `AncrePastille`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PastilleAnchor {
    /// On the call's window; top center without one.
    #[default]
    Auto,
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

/// What the pastille says. The Mac's `ContenuPastille.Forme`, same
/// precedence: ending, paused, marker, silent, starting, recording.
#[derive(Clone, Debug, PartialEq, Serialize, Type)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum PastilleShape {
    /// Nothing to show: the window is hidden.
    Hidden,
    /// A call was detected and is not recorded yet.
    Proposed {
        app: AppRef,
    },
    Recording,
    /// First seconds of a recording: reminder to tell the participants.
    Starting,
    /// The recorded app let go of the microphone.
    Ending {
        app_name: String,
        seconds_left: u32,
    },
    Paused,
    /// A marker was just set, at this position ("12:47").
    Marker {
        position: String,
    },
    /// A track that never heard anything since the start ("Moi", "Autres").
    Silent {
        track: String,
    },
    /// After the stop: the job's step.
    Preparing {
        step: MeetingStep,
    },
    /// The report is ready. Stays until clicked.
    Ready {
        meeting_id: String,
        title: String,
    },
    /// `MeetingSettings::process_after_stop` is off: the tracks wait.
    ToTranscribe {
        job_id: String,
    },
    /// `openable`: a button leads to the Meetings screen, which details it.
    Failed {
        message: String,
        openable: bool,
    },
}

/// Everything the pastille draws. Emitted on every change of shape, and four
/// times a second while recording (clock and levels).
#[derive(Clone, Debug, PartialEq, Serialize, Type, Event)]
pub struct PastilleState {
    pub shape: PastilleShape,
    /// Recorded time, pauses left out.
    pub elapsed_secs: f64,
    /// Level of the microphone track, 0 to 1; `None` without that track.
    pub mic_level: Option<f32>,
    /// Level of the others' track, 0 to 1.
    pub others_level: f32,
    pub notebook_open: bool,
    /// Folded down to the dot and the clock.
    pub collapsed: bool,
}

/// A line of the notebook: a note typed during the meeting, or a bare marker.
/// At the same position a marker comes first. Saved with the meeting as its
/// `notes` ("0:47  text", one per line) and given to the summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct NotebookLine {
    /// Stable for the length of the recording.
    pub id: u32,
    /// Where in the recording, in milliseconds, pauses left out.
    pub position_ms: i64,
    /// `None`: a marker without text.
    pub text: Option<String>,
}

/// The notebook of the recording under way, in time order. Emitted on every
/// change; empty once the recording stops.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct NotebookChanged {
    pub lines: Vec<NotebookLine>,
}

/// What the user answers to a proposed recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ProposalAnswer {
    /// Record this call.
    Record,
    /// Not this time. The same call is not proposed again while it lasts.
    Ignore,
    /// Record, and from now on record this app's calls without asking
    /// (`MeetingSettings::always_record_apps`).
    AlwaysForApp,
    /// Never propose for this app again
    /// (`MeetingSettings::never_record_apps`).
    NeverForApp,
}

/// What to record. The Mac's recording screen: the whole system or one app,
/// with or without the microphone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MeetingStart {
    /// `None` or empty: the text model titles it after the transcription.
    pub title: Option<String>,
    /// Only this app's sound in the others' track (Windows process
    /// loopback); `None`: the whole system. It is also the app whose end of
    /// call is watched.
    pub app: Option<AppRef>,
    /// Record the microphone track ("Moi"). Off: the result is saved as a
    /// transcription, not a meeting, as on the Mac (`preparerReunion`).
    pub microphone: bool,
}

/// Starts a recording. Replaces `start_meeting_recording(title)`, to retire
/// once the screens use this. `Busy` while one is recording or a stopped one
/// waits to be transcribed (`MeetingStep::Pending`); `PermissionDenied` for
/// the microphone; `Io` when no track can open. Emits `MeetingsState` and
/// `PastilleState` (`Starting`).
#[tauri::command]
#[specta::specta]
pub fn start_meeting(request: MeetingStart) -> ApiResult<()> {
    Err(not_implemented("start_meeting"))
}

/// Stops writing both tracks; audio heard meanwhile is dropped and the clock
/// stops.
/// `InvalidInput` when nothing is being recorded. Emits `MeetingsState` and
/// `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn pause_meeting_recording() -> ApiResult<()> {
    Err(not_implemented("pause_meeting_recording"))
}

/// Resumes a paused recording. `InvalidInput` when none is paused.
#[tauri::command]
#[specta::specta]
pub fn resume_meeting_recording() -> ApiResult<()> {
    Err(not_implemented("resume_meeting_recording"))
}

/// Sets a marker at the current position and returns its line. The segment
/// spoken there becomes a favorite of the transcript (as each note's does).
/// `InvalidInput` when nothing is being recorded or the recording is paused.
/// Emits `NotebookChanged` and `PastilleState`. Also the
/// `MeetingSettings::marker_shortcut`, active while recording only.
#[tauri::command]
#[specta::specta]
pub fn add_meeting_marker() -> ApiResult<NotebookLine> {
    Err(not_implemented("add_meeting_marker"))
}

/// The notebook of the recording under way; empty without one.
#[tauri::command]
#[specta::specta]
pub fn get_meeting_notebook() -> ApiResult<Vec<NotebookLine>> {
    Err(not_implemented("get_meeting_notebook"))
}

/// Adds a note at the current position (taken when Enter is pressed, pauses
/// left out), as on the Mac; allowed while paused. The text is trimmed.
/// `InvalidInput` for an empty text or without a recording. Emits
/// `NotebookChanged`. The Mac's notebook neither edits nor deletes a line.
#[tauri::command]
#[specta::specta]
pub fn add_meeting_note(text: String) -> ApiResult<NotebookLine> {
    Err(not_implemented("add_meeting_note"))
}

/// The pastille's state right now, for the window when it loads.
#[tauri::command]
#[specta::specta]
pub fn get_pastille_state() -> ApiResult<PastilleState> {
    Err(not_implemented("get_pastille_state"))
}

/// Folds or unfolds the pastille (double click). Only `Recording`, `Paused`
/// and `Marker` fold; not kept across recordings. Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn set_pastille_collapsed(collapsed: bool) -> ApiResult<()> {
    Err(not_implemented("set_pastille_collapsed"))
}

/// Puts away what the pastille announces after a stop (`Ready`, `Failed`,
/// `ToTranscribe`). Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn dismiss_pastille() -> ApiResult<()> {
    Err(not_implemented("dismiss_pastille"))
}

/// Answers the proposal on screen. `Record` and `AlwaysForApp` start the
/// recording as `start_meeting` does, for that app, with the microphone.
/// Without an answer the proposal goes after `PROPOSAL_SECS`. The Mac's
/// "Toujours" remembers a calendar series (out of scope); murmur remembers
/// the app, as the brief asks.
/// `InvalidInput` when nothing is proposed. Emits `PastilleState`, and
/// `MurmurSettingsChanged` when a rule was added.
#[tauri::command]
#[specta::specta]
pub fn answer_meeting_proposal(answer: ProposalAnswer) -> ApiResult<()> {
    Err(not_implemented("answer_meeting_proposal"))
}

/// Cancels the proposed end: the recording goes on. `InvalidInput` when no
/// end is proposed. Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn continue_meeting_recording() -> ApiResult<()> {
    Err(not_implemented("continue_meeting_recording"))
}

/// Queues a job that waits (`MeetingStep::Pending`): a recording stopped
/// with `process_after_stop` off, or one picked up after a crash (the
/// pastille's "Transcrire"). Transcription only: no title, no summary, as on
/// the Mac. `NotFound`. Emits `MeetingsState`.
#[tauri::command]
#[specta::specta]
pub fn process_meeting_job(id: String) -> ApiResult<()> {
    Err(not_implemented("process_meeting_job"))
}
