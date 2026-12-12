// Filled by workstream P (voices: separation, memory, the `klythi-voix` binary, meeting processing).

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

use std::sync::Arc;

use chrono::{DateTime, SecondsFormat, Utc};
use klythi_core::voiceprints::Store;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};
use tauri_specta::Event;
use uuid::Uuid;

use super::{ApiError, ApiErrorCode, ApiResult};
use crate::meetings::voices as chain;
use crate::meetings::MeetingManager;
use crate::settings::get_settings;

/// Name of the helper binary that separates voices and computes voiceprints,
/// shipped next to the app's executable.
pub const VOICE_TOOL: &str = "klythi-voix";
/// Prefix of a voice that is not named yet (`klythi_core::actions`).
/// Contract constants, for the readers of this file: the code reads the
/// core's.
#[allow(dead_code)]
pub const SPEAKER_PREFIX: &str = klythi_core::actions::SPEAKER_PREFIX;
/// Voiceprints kept per person, the latest.
#[allow(dead_code)]
pub const VOICEPRINTS_PER_PERSON: usize = klythi_core::voiceprints::PER_PERSON;
/// Longest `MeetingSettings::summary_instructions` (template `perso`).
pub const SUMMARY_INSTRUCTIONS_CHARS: usize = 1_000;

/// Whether voices can be told apart on this machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct VoicesStatus {
    /// `MeetingSettings::recognize_voices`.
    pub enabled: bool,
    /// The `klythi-voix` binary is in the bundle.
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

/// A summary template (`klythi_core::summary::Template`).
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
pub fn get_voices_status(app: AppHandle) -> ApiResult<VoicesStatus> {
    Ok(VoicesStatus {
        enabled: get_settings(&app).klythi.meeting.recognize_voices,
        tool_found: chain::find_tool(&app).is_some(),
        models_ready: chain::find_models(&app).is_some(),
    })
}

/// Queues the separation of the voices of a project that has none yet: the
/// others' track of a meeting, or the one track of a file. Progress and
/// failure arrive as a job of `MeetingsState` (`SeparatingVoices`), then the
/// library's `revision` grows. `NotFound`; `MissingTool`; `MissingModel`;
/// `Busy` when the project is already in the queue; `Io` when its audio is
/// gone.
#[tauri::command]
#[specta::specta]
pub fn separate_voices(meetings: State<'_, Arc<MeetingManager>>, id: String) -> ApiResult<()> {
    meetings.queue_voices(parse_id(&id)?)
}

/// The voices of a project that are still numbered, the most talkative
/// first. The screen shows the first four. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn list_unnamed_voices(
    meetings: State<'_, Arc<MeetingManager>>,
    id: String,
) -> ApiResult<Vec<UnnamedVoice>> {
    let id = parse_id(&id)?;
    let library = meetings.library();
    let project = library.get(id).ok_or_else(|| not_found(&id.to_string()))?;
    Ok(unnamed(&project.segments))
}

/// The people whose voice is remembered, by name.
#[tauri::command]
#[specta::specta]
pub fn list_known_people(app: AppHandle) -> ApiResult<Vec<KnownPerson>> {
    let store = chain::read_store(&chain::memory_path(&app)?).map_err(memory_error)?;
    Ok(people(&store))
}

/// Renames a remembered person; onto an existing name, the two are merged.
/// The meetings already transcribed keep the old name. `NotFound`;
/// `InvalidInput` for an empty name. Emits `KnownPeopleChanged`.
#[tauri::command]
#[specta::specta]
pub fn rename_known_person(app: AppHandle, from: String, to: String) -> ApiResult<()> {
    let to = to.trim().to_string();
    if to.is_empty() {
        return Err(ApiError::new(
            ApiErrorCode::InvalidInput,
            "A person needs a name",
        ));
    }
    change_people(&app, |store| {
        if !store.people.contains_key(&from) {
            return Err(not_found(&from));
        }
        store.rename(&from, &to);
        Ok(())
    })
}

/// Forgets a person's voice: the next meetings number it again. `NotFound`.
/// Emits `KnownPeopleChanged`.
#[tauri::command]
#[specta::specta]
pub fn forget_known_person(app: AppHandle, name: String) -> ApiResult<()> {
    change_people(&app, |store| {
        if !store.people.contains_key(&name) {
            return Err(not_found(&name));
        }
        store.forget(&name);
        Ok(())
    })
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
pub fn learn_from_project(app: &tauri::AppHandle, project: &klythi_core::Project) {
    // Off, nothing is learned (`Empreintes.synchroniser`, guard `actif`).
    if !get_settings(app).klythi.meeting.recognize_voices {
        return;
    }
    let learned = chain::memory_path(app).and_then(|path| {
        chain::with_store(&path, |store| {
            let before = store.people.clone();
            store.synchronize(project.id, &project.segments, Utc::now());
            (store.people != before).then(|| people(store))
        })
        .map_err(memory_error)
    });
    match learned {
        Ok(Some(people)) => emit_people(app, people),
        Ok(None) => {}
        Err(e) => log::error!(
            "Voices of project {} not learned: {}",
            project.id,
            e.message
        ),
    }
}

fn parse_id(id: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(id.trim()).map_err(|_| not_found(id))
}

fn not_found(what: &str) -> ApiError {
    ApiError::new(ApiErrorCode::NotFound, format!("Not found: {what}"))
}

fn memory_error(e: klythi_core::voiceprints::VoiceprintError) -> ApiError {
    log::error!("Memory of voices: {e}");
    ApiError::new(ApiErrorCode::Io, e.to_string())
}

/// A change of the memory from the Models screen, then `KnownPeopleChanged`.
fn change_people(
    app: &AppHandle,
    change: impl FnOnce(&mut Store) -> ApiResult<()>,
) -> ApiResult<()> {
    let path = chain::memory_path(app)?;
    let now = chain::with_store(&path, |store| change(store).map(|()| people(store)))
        .map_err(memory_error)??;
    emit_people(app, now);
    Ok(())
}

fn emit_people(app: &AppHandle, people: Vec<KnownPerson>) {
    if let Err(e) = (KnownPeopleChanged { people }).emit(app) {
        log::error!("Failed to emit the known people: {e}");
    }
}

/// The people of the memory, by name; the date is the Mac's (seconds since
/// 2001, `voiceprints::apple_seconds`).
fn people(store: &Store) -> Vec<KnownPerson> {
    store
        .people
        .iter()
        .map(|(name, learned)| {
            let latest = learned.iter().map(|l| l.date).fold(f64::MIN, f64::max);
            let micros = ((latest + 978_307_200.0) * 1e6).round() as i64;
            KnownPerson {
                name: name.clone(),
                samples: learned.len() as u32,
                last_heard: DateTime::<Utc>::from_timestamp_micros(micros)
                    .unwrap_or_default()
                    .to_rfc3339_opts(SecondsFormat::Secs, true),
            }
        })
        .collect()
}

/// The voices still numbered, the most talkative first (`aNommer`,
/// Locuteurs.swift), with the bounds of their longest segment.
fn unnamed(segments: &[klythi_core::Segment]) -> Vec<UnnamedVoice> {
    klythi_core::voices::voices_to_name(segments)
        .into_iter()
        .map(|voice| {
            let end = segments
                .iter()
                .filter(|s| s.start == voice.excerpt && s.speaker.as_deref() == Some(&voice.name))
                .map(|s| s.end)
                .max()
                .unwrap_or(voice.excerpt);
            UnnamedVoice {
                label: voice.name,
                speaking_ms: voice.duration,
                sample_start_ms: voice.excerpt,
                sample_end_ms: end,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use klythi_core::voiceprints::{Voice, MODEL};
    use klythi_core::Segment;

    fn said(text: &str, start: i64, end: i64, speaker: &str) -> Segment {
        let mut segment = Segment::new(text, start, end);
        segment.speaker = Some(speaker.into());
        segment
    }

    #[test]
    fn numbered_voices_come_with_their_longest_segment() {
        let segments = [
            said("Bonjour.", 0, 2000, "Intervenant 2"),
            said("Oui.", 2000, 2500, "Intervenant 1"),
            said("On commence par le budget.", 3000, 9000, "Intervenant 2"),
            said("Merci.", 9000, 9500, "Camille"),
        ];
        assert_eq!(
            unnamed(&segments),
            [
                UnnamedVoice {
                    label: "Intervenant 2".into(),
                    speaking_ms: 8000,
                    sample_start_ms: 3000,
                    sample_end_ms: 9000,
                },
                UnnamedVoice {
                    label: "Intervenant 1".into(),
                    speaking_ms: 500,
                    sample_start_ms: 2000,
                    sample_end_ms: 2500,
                },
            ]
        );
    }

    #[test]
    fn a_known_person_lists_its_samples_and_last_date() {
        let mut store = Store::new(MODEL);
        let project = Uuid::new_v4();
        let at = DateTime::parse_from_rfc3339("2026-11-27T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        store.note(
            project,
            vec![Voice {
                number: 0,
                vector: vec![1.0, 0.0],
                ranges: vec![vec![0, 5000]],
                initial: Some("Intervenant 1".into()),
                sure: false,
            }],
            at,
        );
        store.synchronize(project, &[said("Bonjour.", 0, 5000, "Camille")], at);
        assert_eq!(
            people(&store),
            [KnownPerson {
                name: "Camille".into(),
                samples: 1,
                last_heard: "2026-11-27T10:00:00Z".into(),
            }]
        );
    }
}
