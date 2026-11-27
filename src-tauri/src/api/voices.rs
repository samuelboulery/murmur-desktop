// Filled by workstream P (voices: separation, memory, the `murmur-voix` binary, meeting processing).

//! "Who was speaking?": telling apart the voices of the others' track,
//! naming them, remembering them, and what the text model does with a
//! meeting (title, question).
//!
//! Already there and kept (`meetings::commands`):
//! - `rename_meeting_speaker(id, from, to)` names a voice everywhere it
//!   speaks (transcript, summary, actions). Naming a voice after one that
//!   already speaks in the meeting merges the two: this is the "merge two
//!   voices" of the screen. P adds the learning (`learn_from_project`).
//! - `summarize_meeting(id, template)` queues the report (summary, actions).
//! - `change_meeting_template_setting`, `change_meeting_auto_summary_setting`,
//!   `change_meeting_notes_dir_setting` hold the report's settings.
//!
//! A meeting's processing after the stop (transcription, voices, report,
//! actions, title) runs in the `meetings` queue and reports through the
//! `MeetingsState` event; the voices step is `MeetingStep::SeparatingVoices`.
//!
//! Numbered voices are named `SPEAKER_PREFIX n` ("Intervenant 1"), the most
//! talkative first, as on the Mac. A meeting's voices are separated on its
//! own after the stop; a transcribed file's only on request
//! (`separate_voices`, "Distinguer les voix"). Learning happens on every save
//! of a project, never on the naming gesture itself (`learn_from_project`).
//! `MeetingSettings::recognize_voices` (default on) gives a known person's
//! name to a voice that matches.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

/// Name of the helper binary that separates voices and computes voiceprints,
/// shipped next to the app's executable.
pub const VOICE_TOOL: &str = "murmur-voix";
/// Prefix of a voice that is not named yet (`murmur_core::actions`).
pub const SPEAKER_PREFIX: &str = murmur_core::actions::SPEAKER_PREFIX;
/// Voiceprints kept per person, the latest.
pub const VOICEPRINTS_PER_PERSON: usize = 8;
/// Longest `MeetingSettings::summary_instructions` (template `perso`).
pub const SUMMARY_INSTRUCTIONS_CHARS: usize = 1_000;

/// Whether voices can be told apart on this machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct VoicesStatus {
    /// `MeetingSettings::recognize_voices`.
    pub enabled: bool,
    /// The `murmur-voix` binary is in the bundle.
    pub tool_found: bool,
    /// Both voice models are downloaded (`api::aux_models`).
    pub models_ready: bool,
}

/// A voice of a meeting that is still numbered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct UnnamedVoice {
    /// "Intervenant 2": the `from` of `rename_meeting_speaker`.
    pub label: String,
    /// Total speaking time, in milliseconds.
    pub speaking_ms: i64,
    /// Start of its longest segment, in milliseconds, to listen to it in the
    /// others' track (`MeetingDetail::tracks`).
    pub sample_start_ms: i64,
    pub sample_end_ms: i64,
}

/// A person whose voice is remembered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct KnownPerson {
    pub name: String,
    /// Voiceprints kept, 1 to `VOICEPRINTS_PER_PERSON`.
    pub samples: u32,
    /// RFC 3339, UTC: when the voice was last learned.
    pub last_heard: String,
}

/// The remembered voices changed. Emitted after a naming, a rename or a
/// forget.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct KnownPeopleChanged {
    pub people: Vec<KnownPerson>,
}

/// A summary template (`murmur_core::summary::Template`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SummaryTemplate {
    /// Raw value kept in the files: `general`, `decisions`, `equipe`,
    /// `entretien`, `cours`, `perso`.
    pub id: String,
    /// French name as on the Mac ("Compte rendu et actions").
    pub name: String,
    /// Titles of the report's parts, in order; empty for the short summary
    /// and for the user's own instructions.
    pub parts: Vec<String>,
}

/// Whether voices can be told apart, and what is missing.
#[tauri::command]
#[specta::specta]
pub fn get_voices_status() -> ApiResult<VoicesStatus> {
    Err(not_implemented("get_voices_status"))
}

/// Queues the separation of the voices of a project that has none yet: the
/// others' track of a meeting, or the one track of a file. Progress and
/// failure arrive as a job of `MeetingsState` (`SeparatingVoices`), then the
/// library's `revision` grows. `NotFound`; `MissingTool`; `MissingModel`;
/// `Busy` when the project is already in the queue; `Io` when its audio is
/// gone.
#[tauri::command]
#[specta::specta]
pub fn separate_voices(id: String) -> ApiResult<()> {
    Err(not_implemented("separate_voices"))
}

/// The voices of a project that are still numbered, the most talkative
/// first. The screen shows the first four. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn list_unnamed_voices(id: String) -> ApiResult<Vec<UnnamedVoice>> {
    Err(not_implemented("list_unnamed_voices"))
}

/// The people whose voice is remembered, by name.
#[tauri::command]
#[specta::specta]
pub fn list_known_people() -> ApiResult<Vec<KnownPerson>> {
    Err(not_implemented("list_known_people"))
}

/// Renames a remembered person; onto an existing name, the two are merged.
/// The meetings already transcribed keep the old name. `NotFound`;
/// `InvalidInput` for an empty name. Emits `KnownPeopleChanged`.
#[tauri::command]
#[specta::specta]
pub fn rename_known_person(from: String, to: String) -> ApiResult<()> {
    Err(not_implemented("rename_known_person"))
}

/// Forgets a person's voice: the next meetings number it again. `NotFound`.
/// Emits `KnownPeopleChanged`.
#[tauri::command]
#[specta::specta]
pub fn forget_known_person(name: String) -> ApiResult<()> {
    Err(not_implemented("forget_known_person"))
}

/// The summary templates, in the order of the menus.
#[tauri::command]
#[specta::specta]
pub fn list_summary_templates() -> ApiResult<Vec<SummaryTemplate>> {
    Ok(super::questions::templates())
}

/// Asks the text model for a title, renames the project and returns the
/// title. Waits for the answer. `NotFound`; `NoTextModel`; `Busy` when the
/// text model is taken by a job.
#[tauri::command]
#[specta::specta]
pub async fn title_meeting(app: tauri::AppHandle, id: String) -> ApiResult<String> {
    super::questions::title_meeting_async(app, id).await
}

/// Answers a free question from the project's text alone, in the project's
/// language. Waits for the answer, which is not kept. When the text says
/// nothing about it: "L'enregistrement ne dit rien là-dessus." `NotFound`;
/// `InvalidInput` for an empty question; `NoTextModel`; `Busy`.
#[tauri::command]
#[specta::specta]
pub async fn ask_meeting(app: tauri::AppHandle, id: String, question: String) -> ApiResult<String> {
    super::questions::ask_meeting_async(app, id, question).await
}

/// A passage the answer to `ask_meetings` cites as `[n]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MeetingPassage {
    /// `n` of the citation, from 1.
    pub number: u32,
    pub meeting_id: String,
    pub title: String,
    /// RFC 3339, UTC: the meeting's start.
    pub started_at: String,
    /// Where it is said; `None` for a passage of the summary.
    pub position_ms: Option<i64>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MeetingsAnswer {
    /// "Aucune réunion ne parle de cela." when no passage matches.
    pub answer: String,
    pub passages: Vec<MeetingPassage>,
}

/// Answers a question from every meeting of the library (the Meetings
/// screen), as the Mac's `demanderAuxReunions`: at most 12 passages picked by
/// keywords, cited by number. Waits for the answer, which is not kept.
/// `InvalidInput` for an empty question; `NoTextModel`; `Busy`.
#[tauri::command]
#[specta::specta]
pub async fn ask_meetings(app: tauri::AppHandle, question: String) -> ApiResult<MeetingsAnswer> {
    super::questions::ask_meetings_async(app, question).await
}

/// Seam for workstream L, not a command: call it after every save of a
/// project. Learns the voices that carry a real name and unlearns the ones
/// that lost theirs (the Mac's `Depot.synchroniser`). Never fails the save:
/// errors are logged.
pub fn learn_from_project(app: &tauri::AppHandle, project: &murmur_core::Project) {
    // Stub: nothing is learned yet.
}
