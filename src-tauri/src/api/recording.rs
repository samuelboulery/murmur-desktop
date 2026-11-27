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

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use log::{debug, error, warn};
use murmur_core::detection::{Choice, Config, Decision, Detector, Observation};
use murmur_core::notes::{self, Note};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::modes::AppRef;
use super::settings::MurmurSettingsChanged;
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::meetings::recorder::{ME, OTHERS};
use crate::meetings::{
    JobOutcome, LiveView, MeetingJob, MeetingManager, MeetingStep, StartRequest,
};
use crate::murmur_settings::MeetingSettings;
use crate::platform::{self, MicUser};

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

// The detector reads `murmur_core::detection`'s lists; these stay the
// contract's names, checked against it below.
#[allow(dead_code)]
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
#[allow(dead_code)]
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

/// Longest note the carnet takes, in characters.
pub const NOTE_MAX_CHARS: usize = 2_000;
/// How often the pastille is drawn again while something shows.
const WATCH_TICK: Duration = Duration::from_millis(250);
/// While an end is proposed the microphone is read every second, as the
/// Mac's countdown checks the others' sound (`proposerFin`, `pas`).
const ENDING_POLL: Duration = Duration::from_secs(1);

/* ---------- notebook ---------- */

#[derive(Clone, Debug)]
struct Entry {
    id: u32,
    ms: i64,
    text: Option<String>,
}

/// The markers and notes of the recording under way (`EtatEnregistrement`:
/// `reperes`, `notes`). A line is never changed nor removed, as on the Mac.
#[derive(Clone, Debug, Default)]
pub struct Notebook {
    entries: Vec<Entry>,
    /// The last marker and when it was set (`dernierRepere`).
    last_marker: Option<(i64, Instant)>,
}

impl Notebook {
    fn push(&mut self, ms: i64, text: Option<String>) -> NotebookLine {
        let entry = Entry {
            id: self.entries.len() as u32,
            ms: ms.max(0),
            text,
        };
        self.entries.push(entry.clone());
        NotebookLine {
            id: entry.id,
            position_ms: entry.ms,
            text: entry.text,
        }
    }

    /// A marker at `ms` (`poserRepere`).
    pub fn mark(&mut self, ms: i64, at: Instant) -> NotebookLine {
        let line = self.push(ms, None);
        self.last_marker = Some((line.position_ms, at));
        line
    }

    /// A note at `ms`, trimmed (`noter`). Refused empty or too long.
    pub fn note(&mut self, ms: i64, text: &str) -> ApiResult<NotebookLine> {
        let text = text.trim();
        if text.is_empty() {
            return Err(invalid("The note is empty"));
        }
        if text.chars().count() > NOTE_MAX_CHARS {
            return Err(invalid(format!(
                "A note holds at most {NOTE_MAX_CHARS} characters"
            )));
        }
        // One line per note in the kept text: a line break would split it.
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        Ok(self.push(ms, Some(text)))
    }

    /// Notes and markers in time order; at the same position the marker
    /// first (`LigneCarnet.lignes`, Carnet.swift).
    pub fn lines(&self) -> Vec<NotebookLine> {
        let mut entries = self.entries.clone();
        entries.sort_by_key(|e| (e.ms, e.text.is_some(), e.id));
        entries
            .into_iter()
            .map(|e| NotebookLine {
                id: e.id,
                position_ms: e.ms,
                text: e.text,
            })
            .collect()
    }

    pub fn marks(&self) -> Vec<i64> {
        self.entries
            .iter()
            .filter(|e| e.text.is_none())
            .map(|e| e.ms)
            .collect()
    }

    /// The notes as the meeting keeps them ("0:47  text"); `None` without.
    pub fn notes_text(&self) -> Option<String> {
        let notes: Vec<Note> = self
            .entries
            .iter()
            .filter_map(|e| {
                Some(Note {
                    ms: e.ms,
                    text: e.text.clone()?,
                })
            })
            .collect();
        notes::to_text(&notes)
    }

    pub fn last_marker(&self) -> Option<(i64, Instant)> {
        self.last_marker
    }
}

/* ---------- pastille and detection ---------- */

#[derive(Clone, Debug, PartialEq)]
struct Proposal {
    app: AppRef,
    until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
struct Ending {
    app_name: String,
    deadline: Instant,
}

/// What follows a stop on the pastille (`EtatApp.SuiteReunion`).
#[derive(Clone, Debug, PartialEq)]
enum After {
    Preparing { job_id: String },
    Ready { meeting_id: String, title: String },
    ToTranscribe { job_id: String },
    Failed { message: String, openable: bool },
}

/// What the detection asks for.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Start(AppRef),
    Stop,
}

/// The "always" and "never" lists of `MeetingSettings`.
type Rules = (Vec<String>, Vec<String>);

/// The pastille's detector, with the Mac's timings (`Config::mac`) and the
/// contract's delays, which are the same.
fn detector(enabled: bool) -> Detector {
    Detector::new(Config {
        enabled,
        proposal_ttl_ms: PROPOSAL_SECS * 1000,
        stop_delay_ms: END_COUNTDOWN_SECS * 1000,
        ..Config::mac()
    })
}

/// The pastille's own state and the call detector. Pure: the caller gives
/// the clock, the microphone users and the recording.
struct Watch {
    epoch: Instant,
    detector: Detector,
    /// `MeetingSettings::detect_calls` the detector was built with.
    enabled: bool,
    rules: Rules,
    users: Vec<MicUser>,
    /// `LiveView::since_start` at the last reading, in ms: sound after it
    /// is the others' sound of this reading.
    heard_until_ms: u64,
    next_poll: Option<Instant>,
    proposal: Option<Proposal>,
    ending: Option<Ending>,
    collapsed: bool,
    notebook_open: bool,
    after: Option<(After, Option<Instant>)>,
    /// What the pastille showed last.
    shown: Option<PastilleState>,
}

impl Watch {
    fn new(now: Instant) -> Self {
        Self {
            epoch: now,
            detector: detector(false),
            enabled: false,
            rules: (Vec::new(), Vec::new()),
            users: Vec::new(),
            heard_until_ms: 0,
            next_poll: None,
            proposal: None,
            ending: None,
            collapsed: false,
            notebook_open: false,
            after: None,
            shown: None,
        }
    }

    fn poll_due(&self, now: Instant) -> bool {
        self.next_poll.is_none_or(|at| now >= at)
    }

    /// The detector follows the settings: on or off, and the "always" and
    /// "never" lists. Built with the Mac's timings (`Config::mac`).
    fn follow_settings(&mut self, meeting: &MeetingSettings) {
        if meeting.detect_calls != self.enabled {
            self.enabled = meeting.detect_calls;
            self.detector = detector(self.enabled);
            self.rules = (Vec::new(), Vec::new());
        }
        let rules = (
            meeting.always_record_apps.clone(),
            meeting.never_record_apps.clone(),
        );
        if rules != self.rules {
            self.detector = std::mem::take(&mut self.detector)
                .with_preferences(rules.0.clone(), rules.1.clone());
            self.rules = rules;
        }
    }

    /// One reading (`DetecteurReunion.lancer`, then `proposerReunion` and
    /// `proposerFin` in VueApp.swift).
    fn observe(
        &mut self,
        now: Instant,
        users: Vec<MicUser>,
        recording: Option<&LiveView>,
        meeting: &MeetingSettings,
    ) -> Option<Act> {
        self.follow_settings(meeting);
        self.next_poll = Some(
            now + if self.ending.is_some() {
                ENDING_POLL
            } else {
                Duration::from_secs(DETECTION_POLL_SECS)
            },
        );
        let other_sound = recording.is_some_and(|live| {
            live.tracks
                .iter()
                .any(|t| t.label == OTHERS && t.last_sound_ms > self.heard_until_ms)
        });
        self.heard_until_ms = recording.map_or(0, |live| live.since_start.as_millis() as u64);
        let observation = Observation {
            now_ms: now.saturating_duration_since(self.epoch).as_millis() as u64,
            mic_users: users.iter().map(|u| u.app.id.clone()).collect(),
            recording: recording.is_some(),
            recorded_app: recording.and_then(|live| live.app.as_ref().map(|a| a.id.clone())),
            other_sound,
        };
        let before = std::mem::replace(&mut self.users, users);
        let app_of = |id: &str| -> AppRef {
            self.users
                .iter()
                .chain(before.iter())
                .map(|u| &u.app)
                .chain(recording.and_then(|live| live.app.as_ref()))
                .find(|a| a.id == id)
                .cloned()
                .unwrap_or_else(|| AppRef {
                    id: id.to_string(),
                    name: platform::app_name(id),
                })
        };
        let decision = self.detector.observe(&observation);
        if recording.is_some() {
            self.proposal = None;
        } else {
            self.ending = None;
        }
        if self.detector.proposed().is_none() {
            self.proposal = None;
        }
        match decision {
            Decision::Nothing => None,
            Decision::Propose { app } => {
                self.proposal = Some(Proposal {
                    app: app_of(&app),
                    until: now + Duration::from_secs(PROPOSAL_SECS),
                });
                None
            }
            Decision::Start { app } => Some(Act::Start(app_of(&app))),
            Decision::SuggestStop { app, deadline_ms } => {
                self.ending = Some(Ending {
                    app_name: app_of(&app).name,
                    deadline: now
                        + Duration::from_millis(deadline_ms.saturating_sub(observation.now_ms)),
                });
                self.next_poll = Some(now + ENDING_POLL);
                None
            }
            Decision::Stop { .. } => {
                self.ending = None;
                Some(Act::Stop)
            }
            Decision::KeepRecording => {
                self.ending = None;
                None
            }
        }
    }

    /// The user's answer. Returns the app to record, if any, and the new
    /// "always" and "never" lists when one changed.
    fn answer(
        &mut self,
        answer: ProposalAnswer,
        now: Instant,
    ) -> ApiResult<(Option<AppRef>, Option<Rules>)> {
        let proposal = self
            .proposal
            .take()
            .filter(|p| p.until > now)
            .ok_or_else(|| invalid("No recording is proposed"))?;
        let choice = match answer {
            ProposalAnswer::Record => Choice::Accept,
            ProposalAnswer::Ignore => Choice::Ignore,
            ProposalAnswer::AlwaysForApp => Choice::Always,
            ProposalAnswer::NeverForApp => Choice::Never,
        };
        // The detector may have withdrawn it a moment ago: the click counts.
        let _ = self.detector.choose(choice);
        let id = proposal.app.id.clone();
        let (mut always, mut never) = self.rules.clone();
        let changed = match answer {
            ProposalAnswer::AlwaysForApp => add_rule(&mut always, &mut never, &id),
            ProposalAnswer::NeverForApp => add_rule(&mut never, &mut always, &id),
            _ => false,
        };
        let start = matches!(
            answer,
            ProposalAnswer::Record | ProposalAnswer::AlwaysForApp
        )
        .then_some(proposal.app);
        Ok((start, changed.then_some((always, never))))
    }

    fn continue_recording(&mut self) -> ApiResult<()> {
        self.ending
            .take()
            .ok_or_else(|| invalid("No end of meeting is proposed"))?;
        self.detector.keep_recording();
        Ok(())
    }

    fn announce(&mut self, after: After, now: Instant) {
        // `dureeAffichage`: everything for `ANNOUNCE_SECS`, but `Ready`
        // until clicked, and the preparation until its outcome.
        let until = match after {
            After::Ready { .. } | After::Preparing { .. } => None,
            _ => Some(now + Duration::from_secs(ANNOUNCE_SECS)),
        };
        self.after = Some((after, until));
    }

    fn started(&mut self) {
        self.proposal = None;
        self.ending = None;
        self.after = None;
        self.collapsed = false;
        self.notebook_open = false;
    }

    fn stopped(&mut self, job_id: &str, pending: bool, now: Instant) {
        self.ending = None;
        self.notebook_open = false;
        self.collapsed = false;
        let job_id = job_id.to_string();
        self.announce(
            if pending {
                After::ToTranscribe { job_id }
            } else {
                After::Preparing { job_id }
            },
            now,
        );
    }

    /// A job ended: announced only when it is the one the pastille follows.
    fn job_done(&mut self, job_id: &str, outcome: JobOutcome, now: Instant) {
        let followed = matches!(
            &self.after,
            Some((After::Preparing { job_id: followed }, _)) if followed == job_id
        );
        if !followed {
            return;
        }
        self.announce(
            match outcome {
                JobOutcome::Ready { meeting_id, title } => After::Ready { meeting_id, title },
                JobOutcome::Failed { message } => After::Failed {
                    message,
                    openable: true,
                },
            },
            now,
        );
    }

    /// The pastille (`ContenuPastille.lire`, Pastille.swift).
    fn pastille(
        &mut self,
        recording: Option<&LiveView>,
        jobs: &[MeetingJob],
        now: Instant,
    ) -> PastilleState {
        if let Some(live) = recording {
            let level = |label: &str| {
                live.tracks
                    .iter()
                    .find(|t| t.label == label)
                    .map_or(0.0, |t| t.level)
            };
            let elapsed = live.elapsed.as_secs_f64();
            let shape = if let Some(ending) = &self.ending {
                PastilleShape::Ending {
                    app_name: ending.app_name.clone(),
                    seconds_left: ending
                        .deadline
                        .saturating_duration_since(now)
                        .as_secs_f64()
                        .ceil() as u32,
                }
            } else if live.paused {
                PastilleShape::Paused
            } else if let Some(ms) = live
                .last_marker
                .filter(|(_, at)| {
                    now.saturating_duration_since(*at) < Duration::from_millis(MARKER_FLASH_MS)
                })
                .map(|(ms, _)| ms)
            {
                PastilleShape::Marker {
                    position: notes::clock(ms),
                }
            } else if let Some(track) = silent_track(live) {
                PastilleShape::Silent { track }
            } else if live.microphone && elapsed < CONSENT_REMINDER_SECS as f64 {
                PastilleShape::Starting
            } else {
                PastilleShape::Recording
            };
            let foldable = matches!(
                shape,
                PastilleShape::Recording | PastilleShape::Paused | PastilleShape::Marker { .. }
            );
            return PastilleState {
                shape,
                elapsed_secs: elapsed,
                mic_level: live.microphone.then(|| level(ME)),
                others_level: level(OTHERS),
                notebook_open: self.notebook_open,
                collapsed: self.collapsed && foldable,
            };
        }
        if self.proposal.as_ref().is_some_and(|p| p.until <= now) {
            self.proposal = None;
        }
        if self
            .after
            .as_ref()
            .is_some_and(|(_, until)| until.is_some_and(|until| until <= now))
        {
            self.after = None;
        }
        let shape = if let Some(proposal) = &self.proposal {
            PastilleShape::Proposed {
                app: proposal.app.clone(),
            }
        } else {
            match self.after.as_ref().map(|(after, _)| after) {
                None => PastilleShape::Hidden,
                Some(After::Preparing { job_id }) => match jobs.iter().find(|j| &j.id == job_id) {
                    Some(job) => PastilleShape::Preparing {
                        step: job.step.clone(),
                    },
                    None => PastilleShape::Hidden,
                },
                Some(After::Ready { meeting_id, title }) => PastilleShape::Ready {
                    meeting_id: meeting_id.clone(),
                    title: title.clone(),
                },
                Some(After::ToTranscribe { job_id }) => PastilleShape::ToTranscribe {
                    job_id: job_id.clone(),
                },
                Some(After::Failed { message, openable }) => PastilleShape::Failed {
                    message: message.clone(),
                    openable: *openable,
                },
            }
        };
        PastilleState {
            shape,
            elapsed_secs: 0.0,
            mic_level: None,
            others_level: 0.0,
            notebook_open: false,
            collapsed: false,
        }
    }
}

/// `pisteMuette`: a track cut off now, or one never heard after
/// `SILENT_TRACK_SECS`; nothing while paused.
fn silent_track(live: &LiveView) -> Option<String> {
    if live.paused {
        return None;
    }
    if let Some(cut) = live.tracks.iter().find(|t| t.problem.is_some()) {
        return Some(cut.label.to_string());
    }
    if live.elapsed < Duration::from_secs(SILENT_TRACK_SECS) {
        return None;
    }
    live.tracks
        .iter()
        .find(|t| !t.heard)
        .map(|t| t.label.to_string())
}

/// Adds `id` to `to` and takes it out of `from`. False when nothing changed.
fn add_rule(to: &mut Vec<String>, from: &mut Vec<String>, id: &str) -> bool {
    let before = (to.len(), from.len());
    from.retain(|a| !a.eq_ignore_ascii_case(id));
    if !to.iter().any(|a| a.eq_ignore_ascii_case(id)) {
        to.push(id.to_string());
    }
    before != (to.len(), from.len())
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

static WATCH: OnceLock<Mutex<Watch>> = OnceLock::new();

fn watch() -> MutexGuard<'static, Watch> {
    WATCH
        .get_or_init(|| Mutex::new(Watch::new(Instant::now())))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn manager(app: &AppHandle) -> ApiResult<Arc<MeetingManager>> {
    app.try_state::<Arc<MeetingManager>>()
        .map(|state| Arc::clone(&state))
        .ok_or_else(|| ApiError::new(ApiErrorCode::Internal, "The meetings are not ready"))
}

/// Changes the meeting settings and tells every window. A change that
/// changes nothing writes nothing.
pub(crate) fn update_meeting_settings(app: &AppHandle, change: impl FnOnce(&mut MeetingSettings)) {
    // ponytail: read-modify-write without `set_murmur_settings`'s lock; a
    // write racing a settings save can be lost.
    let mut settings = crate::settings::get_settings(app);
    let before = settings.murmur.meeting.clone();
    change(&mut settings.murmur.meeting);
    if settings.murmur.meeting == before {
        return;
    }
    let murmur = settings.murmur.clone();
    crate::settings::write_settings(app, settings);
    if let Err(e) = (MurmurSettingsChanged { settings: murmur }).emit(app) {
        warn!("Failed to emit MurmurSettingsChanged: {e}");
    }
}

/// The processes holding the microphone; nothing when the system cannot
/// say, which is logged once.
fn read_mic_users() -> Vec<MicUser> {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    match platform::mic_users() {
        Ok(users) => users,
        Err(e) => {
            if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                if e.code == ApiErrorCode::Unsupported {
                    debug!("No call detection here: {e}");
                } else {
                    warn!("The microphone users could not be read: {e}");
                }
            }
            Vec::new()
        }
    }
}

/// Starts the background loop that draws the pastille and watches the
/// calls. Called once, by `MeetingManager::new`. It never opens the
/// microphone: it only reads which processes hold it.
pub(crate) fn spawn_watch(app: AppHandle) {
    let spawned = thread::Builder::new()
        .name("meeting-watch".into())
        .spawn(move || loop {
            step(&app);
            thread::sleep(WATCH_TICK);
        });
    if let Err(e) = spawned {
        error!("The meeting watch could not start: {e}");
    }
}

fn step(app: &AppHandle) {
    let Ok(manager) = manager(app) else {
        return;
    };
    let now = Instant::now();
    if watch().poll_due(now) {
        let meeting = crate::settings::get_settings(app).murmur.meeting;
        let live = manager.live();
        // As on the Mac, nothing is read while detection is off and nothing
        // records.
        let users = if meeting.detect_calls || live.is_some() {
            read_mic_users()
        } else {
            Vec::new()
        };
        let act = watch().observe(now, users, live.as_ref(), &meeting);
        match act {
            Some(Act::Start(target)) => start_for_call(app, &manager, target),
            Some(Act::Stop) => {
                log::info!("The recorded app let go of the microphone: the meeting stops");
                if let Err(e) = manager.stop() {
                    warn!("The meeting did not stop: {e:#}");
                }
            }
            None => {}
        }
    }
    if let Some(wanted) = redraw(app) {
        super::windows::sync_meeting_windows(
            app,
            wanted.visible,
            wanted.target.as_ref(),
            wanted.carnet,
        );
    }
}

/// "Enregistrer" or "Toujours": that app's call, with the microphone.
fn start_for_call(app: &AppHandle, manager: &Arc<MeetingManager>, target: AppRef) {
    let request = StartRequest {
        title: String::new(),
        app: Some(target),
        microphone: true,
    };
    if let Err(e) = manager.start_meeting(request) {
        warn!("The proposed meeting did not start: {e}");
        let pending = manager
            .jobs()
            .into_iter()
            .find(|job| job.step == MeetingStep::Pending);
        let after = match pending {
            // `accepterReunion`: the stopped one still waits, nothing is
            // overwritten.
            Some(job) if e.code == ApiErrorCode::Busy => After::ToTranscribe { job_id: job.id },
            _ => After::Failed {
                message: e.message,
                openable: false,
            },
        };
        watch().announce(after, Instant::now());
        refresh(app);
    }
}

/// What the pastille's and the carnet's windows should be.
struct WindowsWanted {
    visible: bool,
    target: Option<AppRef>,
    carnet: bool,
}

/// Draws the pastille again: emits its state when it changed (always while
/// recording, for the clock and the levels). The windows follow in the
/// watch's next step: a command may run on the main thread, which a window
/// call would wait for.
pub(crate) fn refresh(app: &AppHandle) {
    let _ = redraw(app);
}

fn redraw(app: &AppHandle) -> Option<WindowsWanted> {
    let manager = manager(app).ok()?;
    let live = manager.live();
    let jobs = manager.jobs();
    let (state, changed, target, notebook_open) = {
        let mut watch = watch();
        let state = watch.pastille(live.as_ref(), &jobs, Instant::now());
        let changed = watch.shown.as_ref() != Some(&state);
        watch.shown = Some(state.clone());
        let target = live
            .as_ref()
            .and_then(|l| l.app.clone())
            .or_else(|| watch.proposal.as_ref().map(|p| p.app.clone()));
        (state, changed, target, watch.notebook_open)
    };
    if changed || live.is_some() {
        if let Err(e) = state.clone().emit(app) {
            warn!("Failed to emit PastilleState: {e}");
        }
    }
    Some(WindowsWanted {
        visible: state.shape != PastilleShape::Hidden,
        target,
        carnet: notebook_open && live.is_some(),
    })
}

fn emit_notebook(app: &AppHandle, lines: Vec<NotebookLine>) {
    if let Err(e) = (NotebookChanged { lines }).emit(app) {
        warn!("Failed to emit NotebookChanged: {e}");
    }
}

/// A recording started (by a command or the detection).
pub(crate) fn on_started(app: &AppHandle) {
    watch().started();
    emit_notebook(app, Vec::new());
    refresh(app);
}

/// A recording stopped: the pastille follows its job, or offers
/// "Transcrire" when it waits.
pub(crate) fn on_stopped(app: &AppHandle, job_id: &str, pending: bool) {
    watch().stopped(job_id, pending, Instant::now());
    emit_notebook(app, Vec::new());
    refresh(app);
}

/// The stop left nothing to transcribe: said on the pastille.
pub(crate) fn on_stop_failed(app: &AppHandle, message: &str) {
    watch().announce(
        After::Failed {
            message: message.to_string(),
            openable: false,
        },
        Instant::now(),
    );
    emit_notebook(app, Vec::new());
    refresh(app);
}

pub(crate) fn on_job_done(app: &AppHandle, job_id: &str, outcome: JobOutcome) {
    watch().job_done(job_id, outcome, Instant::now());
    refresh(app);
}

/// Whether the carnet may open: only while recording.
pub(crate) fn set_notebook_open(app: &AppHandle, open: bool) -> ApiResult<()> {
    if open && !manager(app)?.is_recording() {
        return Err(invalid("The notebook opens while recording only"));
    }
    watch().notebook_open = open;
    refresh(app);
    Ok(())
}

/// Opens or closes the carnet (`basculerCarnet`), for its shortcut.
#[allow(dead_code)]
pub(crate) fn toggle_notebook(app: &AppHandle) -> ApiResult<()> {
    let open = !watch().notebook_open;
    set_notebook_open(app, open)
}

/* ---------- commands ---------- */

/// Starts a recording. Replaces `start_meeting_recording(title)`, to retire
/// once the screens use this. `Busy` while one is recording or a stopped one
/// waits to be transcribed (`MeetingStep::Pending`); `PermissionDenied` for
/// the microphone; `Io` when no track can open. Emits `MeetingsState` and
/// `PastilleState` (`Starting`).
///
/// murmur records the whole system's sound in "Autres" even when `app` is
/// given: process loopback is not written yet. `app` is the call whose end
/// is watched.
#[tauri::command]
#[specta::specta]
pub async fn start_meeting(app: AppHandle, request: MeetingStart) -> ApiResult<()> {
    let manager = manager(&app)?;
    let request = StartRequest {
        title: request.title.unwrap_or_default(),
        app: request.app,
        microphone: request.microphone,
    };
    // Opening the devices can take seconds.
    tauri::async_runtime::spawn_blocking(move || manager.start_meeting(request))
        .await
        .map_err(|e| ApiError::new(ApiErrorCode::Internal, e.to_string()))?
}

/// Stops writing both tracks; audio heard meanwhile is dropped and the clock
/// stops.
/// `InvalidInput` when nothing is being recorded. Emits `MeetingsState` and
/// `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn pause_meeting_recording(app: AppHandle) -> ApiResult<()> {
    manager(&app)?.pause()?;
    refresh(&app);
    Ok(())
}

/// Resumes a paused recording. `InvalidInput` when none is paused.
#[tauri::command]
#[specta::specta]
pub fn resume_meeting_recording(app: AppHandle) -> ApiResult<()> {
    manager(&app)?.resume()?;
    refresh(&app);
    Ok(())
}

/// Sets a marker at the current position and returns its line. The segment
/// spoken there becomes a favorite of the transcript (as each note's does).
/// `InvalidInput` when nothing is being recorded or the recording is paused.
/// Emits `NotebookChanged` and `PastilleState`. Also the
/// `MeetingSettings::marker_shortcut`, active while recording only.
#[tauri::command]
#[specta::specta]
pub fn add_meeting_marker(app: AppHandle) -> ApiResult<NotebookLine> {
    let manager = manager(&app)?;
    let line = manager.add_marker()?;
    emit_notebook(&app, manager.notebook());
    refresh(&app);
    Ok(line)
}

/// The notebook of the recording under way; empty without one.
#[tauri::command]
#[specta::specta]
pub fn get_meeting_notebook(app: AppHandle) -> ApiResult<Vec<NotebookLine>> {
    Ok(manager(&app)?.notebook())
}

/// Adds a note at the current position (taken when Enter is pressed, pauses
/// left out), as on the Mac; allowed while paused. The text is trimmed.
/// `InvalidInput` for an empty text or without a recording. Emits
/// `NotebookChanged`. The Mac's notebook neither edits nor deletes a line.
#[tauri::command]
#[specta::specta]
pub fn add_meeting_note(app: AppHandle, text: String) -> ApiResult<NotebookLine> {
    let manager = manager(&app)?;
    let line = manager.add_note(&text)?;
    emit_notebook(&app, manager.notebook());
    Ok(line)
}

/// The pastille's state right now, for the window when it loads.
#[tauri::command]
#[specta::specta]
pub fn get_pastille_state(app: AppHandle) -> ApiResult<PastilleState> {
    let manager = manager(&app)?;
    let (live, jobs) = (manager.live(), manager.jobs());
    Ok(watch().pastille(live.as_ref(), &jobs, Instant::now()))
}

/// Folds or unfolds the pastille (double click). Only `Recording`, `Paused`
/// and `Marker` fold; not kept across recordings. Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn set_pastille_collapsed(app: AppHandle, collapsed: bool) -> ApiResult<()> {
    watch().collapsed = collapsed;
    refresh(&app);
    Ok(())
}

/// Puts away what the pastille announces after a stop (`Ready`, `Failed`,
/// `ToTranscribe`). Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn dismiss_pastille(app: AppHandle) -> ApiResult<()> {
    {
        let mut watch = watch();
        if !matches!(watch.after, Some((After::Preparing { .. }, _))) {
            watch.after = None;
        }
    }
    refresh(&app);
    Ok(())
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
pub async fn answer_meeting_proposal(app: AppHandle, answer: ProposalAnswer) -> ApiResult<()> {
    let manager = manager(&app)?;
    let (start, rules) = watch().answer(answer, Instant::now())?;
    if let Some((always, never)) = rules {
        update_meeting_settings(&app, |meeting| {
            meeting.always_record_apps = always;
            meeting.never_record_apps = never;
        });
    }
    refresh(&app);
    if let Some(target) = start {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || start_for_call(&handle, &manager, target))
            .await
            .map_err(|e| ApiError::new(ApiErrorCode::Internal, e.to_string()))?;
    }
    Ok(())
}

/// Cancels the proposed end: the recording goes on. `InvalidInput` when no
/// end is proposed. Emits `PastilleState`.
#[tauri::command]
#[specta::specta]
pub fn continue_meeting_recording(app: AppHandle) -> ApiResult<()> {
    watch().continue_recording()?;
    refresh(&app);
    Ok(())
}

/// Queues a job that waits (`MeetingStep::Pending`): a recording stopped
/// with `process_after_stop` off, or one picked up after a crash (the
/// pastille's "Transcrire"). Transcription only: no title, no summary, as on
/// the Mac. `NotFound`. Emits `MeetingsState`.
#[tauri::command]
#[specta::specta]
pub fn process_meeting_job(app: AppHandle, id: String) -> ApiResult<()> {
    manager(&app)?.process_pending(&id)?;
    watch().announce(After::Preparing { job_id: id }, Instant::now());
    refresh(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meetings::LiveTrack;

    fn user(id: &str) -> MicUser {
        MicUser {
            pid: 7,
            app: AppRef {
                id: id.into(),
                name: platform::app_name(id),
            },
        }
    }

    fn settings(detect: bool) -> MeetingSettings {
        MeetingSettings {
            detect_calls: detect,
            ..MeetingSettings::default()
        }
    }

    fn live(elapsed_s: u64, app: Option<&str>, others_sound_ms: u64) -> LiveView {
        let track = |label: &'static str, last_sound_ms| LiveTrack {
            label,
            level: 0.5,
            heard: true,
            problem: None,
            last_sound_ms,
        };
        LiveView {
            elapsed: Duration::from_secs(elapsed_s),
            since_start: Duration::from_secs(elapsed_s),
            paused: false,
            microphone: true,
            app: app.map(|id| user(id).app),
            tracks: vec![track(OTHERS, others_sound_ms), track(ME, 1)],
            last_marker: None,
        }
    }

    /// Readings every `DETECTION_POLL_SECS` from `start`.
    struct Clock {
        start: Instant,
        s: u64,
    }

    impl Clock {
        fn new() -> Self {
            Self {
                start: Instant::now(),
                s: 0,
            }
        }
        fn at(&mut self, s: u64) -> Instant {
            self.s = s;
            self.start + Duration::from_secs(s)
        }
    }

    fn shape(watch: &mut Watch, rec: Option<&LiveView>, now: Instant) -> PastilleShape {
        watch.pastille(rec, &[], now).shape
    }

    #[test]
    fn the_contract_lists_are_the_detectors() {
        for app in CALL_APPS.iter().chain(BROWSERS) {
            let known = murmur_core::detection::is_meeting_app(app);
            // Not known to the detector (murmur-core): reported to the orchestrator.
            assert!(
                known || ["opera.exe", "vivaldi.exe", "whatsapp.root.exe"].contains(app),
                "{app}"
            );
        }
    }

    #[test]
    fn a_call_is_proposed_once_then_withdrawn() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let on = settings(true);
        let now = clock.at(0);
        assert_eq!(
            watch.observe(now, vec![user("spotify.exe")], None, &on),
            None
        );
        assert_eq!(shape(&mut watch, None, now), PastilleShape::Hidden);
        let now = clock.at(5);
        assert_eq!(watch.observe(now, vec![user("Teams.exe")], None, &on), None);
        assert_eq!(
            shape(&mut watch, None, now),
            PastilleShape::Proposed {
                app: AppRef {
                    id: "Teams.exe".into(),
                    name: "Microsoft Teams".into()
                }
            }
        );
        // Still at the microphone: not proposed again; gone after 30 s.
        let now = clock.at(10);
        assert_eq!(watch.observe(now, vec![user("Teams.exe")], None, &on), None);
        assert!(matches!(
            shape(&mut watch, None, now),
            PastilleShape::Proposed { .. }
        ));
        let now = clock.at(35);
        assert_eq!(shape(&mut watch, None, now), PastilleShape::Hidden);
        assert!(
            watch.answer(ProposalAnswer::Record, now).is_err(),
            "nothing left to answer"
        );
    }

    #[test]
    fn detection_off_proposes_nothing() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let now = clock.at(0);
        watch.observe(now, vec![user("zoom.exe")], None, &settings(false));
        assert_eq!(shape(&mut watch, None, now), PastilleShape::Hidden);
    }

    #[test]
    fn record_starts_that_app_and_never_is_remembered() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let now = clock.at(0);
        watch.observe(now, vec![user("zoom.exe")], None, &settings(true));
        let (start, rules) = watch.answer(ProposalAnswer::Record, now).unwrap();
        assert_eq!(start.unwrap().id, "zoom.exe");
        assert_eq!(rules, None);

        // "Ignore": nothing starts, and the same call is not proposed again.
        let mut watch = Watch::new(clock.at(0));
        watch.observe(clock.at(0), vec![user("zoom.exe")], None, &settings(true));
        let (start, _) = watch.answer(ProposalAnswer::Ignore, clock.at(1)).unwrap();
        assert_eq!(start, None);
        watch.observe(clock.at(5), vec![user("zoom.exe")], None, &settings(true));
        assert_eq!(shape(&mut watch, None, clock.at(5)), PastilleShape::Hidden);

        // "Never": saved, and the app is not proposed in its next call.
        let mut watch = Watch::new(clock.at(0));
        watch.observe(clock.at(0), vec![user("zoom.exe")], None, &settings(true));
        let (start, rules) = watch
            .answer(ProposalAnswer::NeverForApp, clock.at(1))
            .unwrap();
        assert_eq!(start, None);
        let (always, never) = rules.unwrap();
        assert!(always.is_empty());
        assert_eq!(never, ["zoom.exe"]);
        let mut saved = settings(true);
        saved.never_record_apps = never;
        watch.observe(clock.at(5), vec![], None, &saved);
        watch.observe(clock.at(10), vec![user("zoom.exe")], None, &saved);
        assert_eq!(shape(&mut watch, None, clock.at(10)), PastilleShape::Hidden);

        // "Always": the next call starts without a click.
        let mut saved = settings(true);
        saved.always_record_apps = vec!["zoom.exe".into()];
        let mut watch = Watch::new(clock.at(0));
        let act = watch.observe(clock.at(0), vec![user("zoom.exe")], None, &saved);
        assert_eq!(act, Some(Act::Start(user("zoom.exe").app)));
    }

    #[test]
    fn nothing_is_proposed_while_recording() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let rec = live(30, None, 0);
        let act = watch.observe(
            clock.at(0),
            vec![user("zoom.exe")],
            Some(&rec),
            &settings(true),
        );
        assert_eq!(act, None);
        assert_eq!(
            shape(&mut watch, Some(&rec), clock.at(0)),
            PastilleShape::Recording
        );
    }

    #[test]
    fn the_end_of_the_call_counts_down_then_stops() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let on = settings(true);
        let rec = live(30, Some("zoom.exe"), 0);
        assert_eq!(
            watch.observe(clock.at(0), vec![user("zoom.exe")], Some(&rec), &on),
            None
        );
        // Zoom lets go: the end is proposed, read every second from then on.
        let now = clock.at(5);
        assert_eq!(watch.observe(now, vec![], Some(&rec), &on), None);
        assert_eq!(
            shape(&mut watch, Some(&rec), now),
            PastilleShape::Ending {
                app_name: "Zoom".into(),
                seconds_left: 60
            }
        );
        assert_eq!(watch.next_poll, Some(now + ENDING_POLL));
        assert!(matches!(
            shape(&mut watch, Some(&rec), clock.at(35)),
            PastilleShape::Ending {
                seconds_left: 30,
                ..
            }
        ));
        assert_eq!(watch.observe(clock.at(64), vec![], Some(&rec), &on), None);
        assert_eq!(
            watch.observe(clock.at(65), vec![], Some(&rec), &on),
            Some(Act::Stop)
        );
        assert_eq!(
            shape(&mut watch, Some(&rec), clock.at(65)),
            PastilleShape::Recording
        );
    }

    #[test]
    fn the_others_sound_or_continue_keeps_the_recording() {
        let mut clock = Clock::new();
        let mut watch = Watch::new(clock.at(0));
        let on = settings(true);
        let rec = live(30, Some("zoom.exe"), 0);
        watch.observe(clock.at(0), vec![user("zoom.exe")], Some(&rec), &on);
        watch.observe(clock.at(5), vec![], Some(&rec), &on);
        // The others are heard after that reading: the end is withdrawn.
        let mut heard = live(36, Some("zoom.exe"), 35_500);
        heard.since_start = Duration::from_secs(36);
        assert_eq!(watch.observe(clock.at(6), vec![], Some(&heard), &on), None);
        assert_eq!(
            shape(&mut watch, Some(&heard), clock.at(6)),
            PastilleShape::Recording
        );

        // "Continuer" withdraws it too; refused when nothing is proposed.
        let mut watch = Watch::new(clock.at(0));
        watch.observe(clock.at(0), vec![user("zoom.exe")], Some(&rec), &on);
        watch.observe(clock.at(5), vec![], Some(&rec), &on);
        watch.continue_recording().unwrap();
        assert!(watch.continue_recording().is_err());
        assert_eq!(watch.observe(clock.at(70), vec![], Some(&rec), &on), None);
    }

    #[test]
    fn the_pastille_follows_the_macs_precedence() {
        let mut watch = Watch::new(Instant::now());
        let now = Instant::now();
        let mut rec = live(3, None, 0);
        assert_eq!(shape(&mut watch, Some(&rec), now), PastilleShape::Starting);
        rec.microphone = false;
        assert_eq!(shape(&mut watch, Some(&rec), now), PastilleShape::Recording);
        let state = watch.pastille(Some(&rec), &[], now);
        assert_eq!(state.mic_level, None, "no microphone track, no level");
        rec.elapsed = Duration::from_secs(25);
        rec.tracks[0].heard = false;
        assert_eq!(
            shape(&mut watch, Some(&rec), now),
            PastilleShape::Silent {
                track: OTHERS.into()
            }
        );
        rec.last_marker = Some((767_000, now - Duration::from_secs(1)));
        assert_eq!(
            shape(&mut watch, Some(&rec), now),
            PastilleShape::Marker {
                position: "12:47".into()
            }
        );
        rec.paused = true;
        assert_eq!(shape(&mut watch, Some(&rec), now), PastilleShape::Paused);
        watch.collapsed = true;
        assert!(watch.pastille(Some(&rec), &[], now).collapsed);
        rec.paused = false;
        rec.last_marker = None;
        assert!(
            !watch.pastille(Some(&rec), &[], now).collapsed,
            "a silent track shows even when folded"
        );
    }

    #[test]
    fn after_the_stop_the_pastille_follows_the_job() {
        let now = Instant::now();
        let mut watch = Watch::new(now);
        watch.stopped("2026-11-27_10-00-00", false, now);
        let jobs = [MeetingJob {
            id: "2026-11-27_10-00-00".into(),
            title: String::new(),
            step: MeetingStep::Waiting,
        }];
        assert_eq!(
            watch.pastille(None, &jobs, now).shape,
            PastilleShape::Preparing {
                step: MeetingStep::Waiting
            }
        );
        watch.job_done(
            "another",
            JobOutcome::Failed {
                message: "x".into(),
            },
            now,
        );
        assert!(matches!(
            watch.pastille(None, &jobs, now).shape,
            PastilleShape::Preparing { .. }
        ));
        watch.job_done(
            "2026-11-27_10-00-00",
            JobOutcome::Ready {
                meeting_id: "id".into(),
                title: "Point d'équipe".into(),
            },
            now,
        );
        // Ready stays until clicked.
        let later = now + Duration::from_secs(3_600);
        assert!(matches!(
            watch.pastille(None, &[], later).shape,
            PastilleShape::Ready { .. }
        ));

        // A waiting job: "Transcrire" for 10 s.
        watch.stopped("b", true, now);
        assert!(matches!(
            watch.pastille(None, &[], now).shape,
            PastilleShape::ToTranscribe { .. }
        ));
        assert_eq!(
            watch
                .pastille(None, &[], now + Duration::from_secs(ANNOUNCE_SECS))
                .shape,
            PastilleShape::Hidden
        );
    }

    #[test]
    fn the_notebook_keeps_lines_in_time_order_markers_first() {
        let mut notebook = Notebook::default();
        let now = Instant::now();
        let note = notebook.note(5_000, "  Tour de table  ").unwrap();
        assert_eq!(note.text.as_deref(), Some("Tour de table"));
        let marker = notebook.mark(5_000, now);
        notebook.note(65_000, "Budget\nà revoir").unwrap();
        assert!(notebook.note(70_000, "   ").is_err());
        assert!(notebook
            .note(70_000, &"a".repeat(NOTE_MAX_CHARS + 1))
            .is_err());
        let lines = notebook.lines();
        assert_eq!(lines[0], marker, "at the same position the marker first");
        assert_eq!(lines[1], note);
        assert_eq!(lines.iter().map(|l| l.id).collect::<Vec<_>>(), [1, 0, 2]);
        assert_eq!(notebook.marks(), [5_000]);
        assert_eq!(
            notebook.notes_text().unwrap(),
            "0:05  Tour de table\n1:05  Budget à revoir"
        );
        assert_eq!(notebook.last_marker(), Some((5_000, now)));
        assert_eq!(Notebook::default().notes_text(), None);
    }
}
