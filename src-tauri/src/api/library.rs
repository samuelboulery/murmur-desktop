// Filled by workstream L (library, editor, files, exports).

//! The library (transcribed files and meetings, one JSON file each, in the
//! Mac's format) and the editor of an open project.
//!
//! The library is the one `MeetingManager::library()` already opens
//! (`<app data>/bibliotheque`); every write goes through it and then calls
//! `MeetingManager::touch_library()`, which grows `MeetingsState::revision`:
//! lists read again when it changes. After each save, call
//! `api::voices::learn_from_project`.
//!
//! Already there and kept (`meetings::commands`), all of which work on any
//! project of the library, meeting or not:
//! - `rename_meeting(id, title)` renames a project.
//! - `delete_meeting(id)` moves its file to the library's `corbeille`
//!   folder; the audio stays.
//! - `list_meetings(query)` lists the meetings for the Meetings screen.
//! - `set_meeting_action_done(id, index, done)` ticks an action.
//!
//! To retire once the screens use `open_project`: `get_meeting` and its
//! `MeetingDetail`, which carry neither favorites nor the undo state.
//!
//! The editor's undo stack lives in the process's memory, one per open
//! project (`open_project` creates it, `close_project` drops it), at most
//! `UNDO_LEVELS` snapshots of the project's segments, summary and actions
//! (the Mac keeps the segments only, so renaming a numbered voice could not
//! undo its summary: murmur keeps all three). Consecutive `SetText` on the
//! same segment are one undo step, as the Mac's keystrokes are. Each edit is
//! saved to the library at once; nothing of the stack survives a restart.
//! No redo, as on the Mac.

use serde::{Deserialize, Serialize};
use specta::Type;

use super::{not_implemented, ApiResult};
use crate::meetings::commands::{MeetingActionView, MeetingTrackFile};

/// Undo levels kept per open project.
pub const UNDO_LEVELS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    /// A transcribed file.
    Transcription,
    Meeting,
}

/// Order of the list. `murmur_core::library::Sort`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    #[default]
    Modified,
    Created,
    Title,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, Type)]
pub struct LibraryQuery {
    /// Words to find in titles, tags and what was said, ignoring case and
    /// accents. `None` or empty: everything.
    pub search: Option<String>,
    /// `None`: both kinds.
    pub kind: Option<ProjectKind>,
    /// Only the projects that carry this tag.
    pub tag: Option<String>,
    /// Only the projects with at least one favorite segment.
    pub favorites_only: bool,
    pub sort: LibrarySort,
}

/// A project as a row of the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct LibraryItem {
    pub id: String,
    pub title: String,
    pub kind: ProjectKind,
    /// RFC 3339, UTC.
    pub created_at: String,
    pub modified_at: String,
    /// When the meeting started; `None` for a file.
    pub started_at: Option<String>,
    pub duration_secs: Option<f64>,
    pub language: String,
    pub tags: Vec<String>,
    /// Favorite segments.
    pub favorites: u32,
    /// Words of the transcript, for the row's subtitle.
    pub word_count: u32,
    pub has_summary: bool,
    /// Actions of the report that are not done.
    pub actions_left: u32,
    /// File name of the transcribed media; `None` for a meeting.
    pub source_name: Option<String>,
}

/// A segment as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SegmentView {
    /// A named voice, or the track ("Moi", "Autres"); `None` for a lone
    /// track. A track prefix kept in the stored text is split off here, as
    /// `MeetingSegmentView` does.
    pub speaker: Option<String>,
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub favorite: bool,
}

/// What a meeting carries on top of a transcribed file.
#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingMeta {
    /// RFC 3339, UTC.
    pub started_at: String,
    /// Displayed name of the app that was recorded, when one was detected.
    pub app: Option<String>,
    /// Raw value of the template of the last report (`SummaryTemplate::id`).
    pub template: String,
    pub actions: Vec<MeetingActionView>,
}

/// An open project, whole. Returned by every command that changes it, so the
/// editor never patches by hand.
#[derive(Clone, Debug, Serialize, Type)]
pub struct ProjectDetail {
    pub id: String,
    pub title: String,
    pub kind: ProjectKind,
    pub language: String,
    pub created_at: String,
    pub modified_at: String,
    pub duration_secs: Option<f64>,
    /// Time the transcription took.
    pub processing_secs: Option<f64>,
    /// Path of the transcribed media; for a meeting, its first track. It may
    /// have moved since.
    pub source: Option<String>,
    /// The audio still on disk: the tracks of a meeting, or the media of a
    /// file under the label "".
    pub tracks: Vec<MeetingTrackFile>,
    pub summary: Option<String>,
    /// Notebook notes, one per line ("0:47  text").
    pub notes: Option<String>,
    pub tags: Vec<String>,
    pub segments: Vec<SegmentView>,
    /// Every speaker of the segments, in order of first appearance.
    pub speakers: Vec<String>,
    /// `None` for a transcribed file.
    pub meeting: Option<MeetingMeta>,
    /// The segments still are the ones first transcribed: the json export
    /// with words is allowed.
    pub words_exportable: bool,
    /// `undo_project` has something to undo.
    pub can_undo: bool,
}

/// One edit of an open project. `index` is the segment's rank in
/// `ProjectDetail::segments`; out of range is `InvalidInput`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    /// Corrects a segment's text. An empty text is `InvalidInput`: use
    /// `DeleteSegment`.
    SetText {
        index: u32,
        text: String,
    },
    /// Joins a segment with the next one: texts joined by a space, the
    /// first's start, the second's end, the first's speaker; favorite if
    /// either is.
    MergeWithNext {
        index: u32,
    },
    /// Cuts a segment in two before the character at `at_char` (a count of
    /// Unicode scalar values in `SegmentView::text`; the Mac cuts where a
    /// newline is typed). Parts are trimmed, the time shared in proportion
    /// to the characters, speaker and favorite copied to both.
    Split {
        index: u32,
        at_char: u32,
    },
    /// Gives one segment a speaker, or none.
    SetSpeaker {
        index: u32,
        speaker: Option<String>,
    },
    /// Renames a speaker everywhere: segments, summary and actions. Onto a
    /// name that already speaks, the two are merged.
    RenameSpeaker {
        from: String,
        to: String,
    },
    DeleteSegment {
        index: u32,
    },
    /// Deletes every segment whose text is the one of `index`, trimmed,
    /// ignoring case and accents ("Supprimer toutes les occurrences").
    DeleteMatching {
        index: u32,
    },
    SetFavorite {
        index: u32,
        favorite: bool,
    },
    /// An empty segment after `index`, at the end of it.
    InsertAfter {
        index: u32,
    },
    /// Moves a segment's bounds; the start is held in `[0, end]`.
    SetBounds {
        index: u32,
        start_ms: i64,
        end_ms: i64,
    },
    /// Shifts every segment by `delta_ms`, never below 0.
    ShiftAll {
        delta_ms: i64,
    },
    /// Replaces `find` by `replace` in every segment, ignoring case and
    /// accents, keeping speakers and favorites. Nothing found: `InvalidInput`.
    ReplaceAll {
        find: String,
        replace: String,
    },
    /// Merges the segments into sentences, up to `.`, `!`, `?` or `...`
    /// ("Fusionner en phrases").
    MergeIntoSentences,
    /// Merges consecutive segments of the same text ("Nettoyer le texte",
    /// `murmur_core::editing::clean`).
    Clean,
}

/// The projects that match, in the query's order.
#[tauri::command]
#[specta::specta]
pub fn list_library(query: LibraryQuery) -> ApiResult<Vec<LibraryItem>> {
    Err(not_implemented("list_library"))
}

/// Opens a project for reading and editing, with an empty undo stack. Opening
/// one that is already open keeps its stack. `NotFound`; `Busy` while it is
/// a meeting still being processed.
#[tauri::command]
#[specta::specta]
pub fn open_project(id: String) -> ApiResult<ProjectDetail> {
    Err(not_implemented("open_project"))
}

/// Drops the project's undo stack. Unknown or closed ids are fine.
#[tauri::command]
#[specta::specta]
pub fn close_project(id: String) -> ApiResult<()> {
    Err(not_implemented("close_project"))
}

/// Applies one edit, saves the project and returns it. The state before goes
/// on the undo stack. `NotFound` when the project is not open;
/// `InvalidInput`; `Busy` while the project is being transcribed or
/// summarized; `Io` when the save fails (the edit is then not applied).
#[tauri::command]
#[specta::specta]
pub fn edit_project(id: String, op: EditOp) -> ApiResult<ProjectDetail> {
    Err(not_implemented("edit_project"))
}

/// Takes back the last edit, saves and returns the project. `NotFound` when
/// the project is not open; `InvalidInput` when there is nothing to undo.
#[tauri::command]
#[specta::specta]
pub fn undo_project(id: String) -> ApiResult<ProjectDetail> {
    Err(not_implemented("undo_project"))
}

/// Replaces the project's tags and returns them as kept: trimmed, without
/// duplicates up to case and accents, a tag already in use keeping its
/// spelling. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn set_project_tags(id: String, tags: Vec<String>) -> ApiResult<Vec<String>> {
    Err(not_implemented("set_project_tags"))
}

/// Every tag in use in the library, in alphabetical order.
#[tauri::command]
#[specta::specta]
pub fn list_library_tags() -> ApiResult<Vec<String>> {
    Err(not_implemented("list_library_tags"))
}

/// Shows the project's media (a meeting's first track) in the file manager.
/// `NotFound`; `Io` when the file is gone.
#[tauri::command]
#[specta::specta]
pub fn reveal_project_source(id: String) -> ApiResult<()> {
    Err(not_implemented("reveal_project_source"))
}

/// Seam for workstream P, not a command: replaces a project's segments
/// from outside the editor (voices separated), saves it, pushes the state
/// before on its undo stack when it is open (the Mac's "Distinguer les voix"
/// is undone by Cmd+Z), learns its voices and grows the library's revision.
pub fn replace_segments(
    app: &tauri::AppHandle,
    id: &str,
    segments: Vec<murmur_core::Segment>,
) -> ApiResult<()> {
    Err(not_implemented("library::replace_segments"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_reaches_rust_as_a_tagged_object() {
        let op: EditOp = serde_json::from_str(r#"{"op":"split","index":3,"at_char":12}"#).unwrap();
        assert_eq!(
            op,
            EditOp::Split {
                index: 3,
                at_char: 12
            }
        );
        let op: EditOp =
            serde_json::from_str(r#"{"op":"set_speaker","index":0,"speaker":null}"#).unwrap();
        assert_eq!(
            op,
            EditOp::SetSpeaker {
                index: 0,
                speaker: None
            }
        );
    }
}
