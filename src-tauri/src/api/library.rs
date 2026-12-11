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

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use chrono::{DateTime, SubsecRound, Utc};
use murmur_core::editing;
use murmur_core::library::{Library, LibraryError, Sort};
use murmur_core::{Action, Project, Segment};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use super::{voices, ApiError, ApiErrorCode, ApiResult};
use crate::meetings::commands::{MeetingActionView, MeetingTrackFile};
use crate::meetings::recorder::{ME, OTHERS};
use crate::meetings::MeetingManager;

type Meetings<'a> = State<'a, Arc<MeetingManager>>;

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

// MARK: Helpers

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

fn not_found(id: Uuid) -> ApiError {
    ApiError::new(
        ApiErrorCode::NotFound,
        format!("No project {id} in the library"),
    )
}

fn not_open(id: Uuid) -> ApiError {
    ApiError::new(ApiErrorCode::NotFound, format!("Project {id} is not open"))
}

fn io_error(error: LibraryError) -> ApiError {
    log::error!("library write failed: {error}");
    ApiError::new(ApiErrorCode::Io, error.to_string())
}

/// An id is a UUID, never a path.
fn parse_id(id: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(id).map_err(|_| invalid(format!("Not a project id: {id}")))
}

/// Seconds precision, as the files keep it.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(0)
}

fn kind_of(project: &Project) -> ProjectKind {
    if project.meeting.is_some() {
        ProjectKind::Meeting
    } else {
        ProjectKind::Transcription
    }
}

/// `Busy` while a job of the meetings queue works on the project.
// A project being transcribed is not in the library yet; only a new summary
// shares its id with a job.
fn ensure_idle(meetings: &MeetingManager, id: Uuid) -> ApiResult<()> {
    let id = id.to_string();
    let busy = meetings
        .state()
        .jobs
        .iter()
        .any(|job| job.id.eq_ignore_ascii_case(&id));
    if busy {
        return Err(ApiError::new(
            ApiErrorCode::Busy,
            format!("Project {id} is being processed"),
        ));
    }
    Ok(())
}

// MARK: Views

fn item(project: &Project) -> LibraryItem {
    let actions = project.meeting.as_ref().map_or(&[][..], |m| &m.actions);
    LibraryItem {
        id: project.id.to_string(),
        title: project.title.clone(),
        kind: kind_of(project),
        created_at: project.created.to_rfc3339(),
        modified_at: project.modified.to_rfc3339(),
        started_at: project.meeting.as_ref().map(|m| m.start.to_rfc3339()),
        duration_secs: project.audio_duration,
        language: project.language.clone(),
        tags: project.tags.clone().unwrap_or_default(),
        favorites: u32::try_from(project.favorites()).unwrap_or(u32::MAX),
        word_count: u32::try_from(
            project
                .segments
                .iter()
                .map(|s| s.text.split_whitespace().count())
                .sum::<usize>(),
        )
        .unwrap_or(u32::MAX),
        has_summary: project
            .summary
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty()),
        actions_left: u32::try_from(actions.iter().filter(|a| !a.done).count()).unwrap_or(u32::MAX),
        source_name: match project.meeting {
            Some(_) => None,
            None => project
                .source
                .as_deref()
                .and_then(|s| Path::new(s).file_name())
                .map(|n| n.to_string_lossy().into_owned()),
        },
    }
}

/// A segment as shown: its voice apart from its text. A segment without a
/// named voice carries its track as a prefix of its text.
// Same split as `meetings::commands::view`, which is private.
fn segment_view(segment: &Segment) -> SegmentView {
    let (speaker, text) = match &segment.speaker {
        Some(speaker) => (Some(speaker.clone()), segment.text.clone()),
        None => [OTHERS, ME]
            .iter()
            .find_map(|label| {
                segment
                    .text
                    .strip_prefix(&format!("{label} : "))
                    .map(|text| (Some(label.to_string()), text.to_string()))
            })
            .unwrap_or((None, segment.text.clone())),
    };
    SegmentView {
        speaker,
        text,
        start_ms: segment.start,
        end_ms: segment.end,
        favorite: segment.favorite,
    }
}

/// The audio still on disk: `<stamp>/autres/<stamp>.wav` and
/// `<stamp>/moi/<stamp>.wav` for a meeting, the media itself (label "") for a
/// file.
// The meeting part is `meetings::commands::tracks_of`, which is private.
fn tracks_of(project: &Project) -> Vec<MeetingTrackFile> {
    let Some(source) = project.source.as_deref().map(Path::new) else {
        return Vec::new();
    };
    if project.meeting.is_none() {
        return if source.is_file() {
            crate::media_scope::allow(source);
            vec![MeetingTrackFile {
                label: String::new(),
                path: source.to_string_lossy().into_owned(),
            }]
        } else {
            Vec::new()
        };
    }
    let (Some(name), Some(recording)) =
        (source.file_name(), source.parent().and_then(Path::parent))
    else {
        return Vec::new();
    };
    [OTHERS, ME]
        .iter()
        .filter_map(|label| {
            let path = recording.join(label.to_lowercase()).join(name);
            path.is_file().then(|| {
                crate::media_scope::allow(&path);
                MeetingTrackFile {
                    label: label.to_string(),
                    path: path.to_string_lossy().into_owned(),
                }
            })
        })
        .collect()
}

fn detail(project: &Project, can_undo: bool) -> ProjectDetail {
    let segments: Vec<SegmentView> = project.segments.iter().map(segment_view).collect();
    let mut speakers: Vec<String> = Vec::new();
    for speaker in segments.iter().filter_map(|s| s.speaker.as_ref()) {
        if !speakers.contains(speaker) {
            speakers.push(speaker.clone());
        }
    }
    ProjectDetail {
        id: project.id.to_string(),
        title: project.title.clone(),
        kind: kind_of(project),
        language: project.language.clone(),
        created_at: project.created.to_rfc3339(),
        modified_at: project.modified.to_rfc3339(),
        duration_secs: project.audio_duration,
        processing_secs: project.processing_duration,
        source: project.source.clone(),
        tracks: tracks_of(project),
        summary: project.summary.clone(),
        notes: project.notes.clone(),
        tags: project.tags.clone().unwrap_or_default(),
        segments,
        speakers,
        meeting: project.meeting.as_ref().map(|m| MeetingMeta {
            started_at: m.start.to_rfc3339(),
            app: m.app.clone(),
            template: m.template.clone(),
            actions: m
                .actions
                .iter()
                .map(|a| MeetingActionView {
                    text: a.text.clone(),
                    done: a.done,
                })
                .collect(),
        }),
        words_exportable: project.detailed.len() == project.segments.len()
            && project
                .detailed
                .iter()
                .zip(&project.segments)
                .all(|(d, s)| d.segment == *s),
        can_undo,
    }
}

// MARK: Undo stacks

/// What an edit can change and an undo gives back.
#[derive(Clone)]
struct Snapshot {
    segments: Vec<Segment>,
    summary: Option<String>,
    actions: Vec<Action>,
}

impl Snapshot {
    fn of(project: &Project) -> Self {
        Self {
            segments: project.segments.clone(),
            summary: project.summary.clone(),
            actions: project
                .meeting
                .as_ref()
                .map(|m| m.actions.clone())
                .unwrap_or_default(),
        }
    }

    fn restore(self, project: &mut Project) {
        project.segments = self.segments;
        project.summary = self.summary;
        if let Some(meeting) = &mut project.meeting {
            meeting.actions = self.actions;
        }
    }
}

/// `murmur_core::editing::History` keeps the segments only; the contract
/// wants the summary and the actions too, so this stack is the contract's own.
#[derive(Default)]
struct Stack {
    levels: VecDeque<Snapshot>,
    /// Segment being typed in: its successive `SetText` make one level.
    typing: Option<usize>,
}

impl Stack {
    fn push(&mut self, before: &Project) {
        if self.levels.len() == UNDO_LEVELS {
            self.levels.pop_front();
        }
        self.levels.push_back(Snapshot::of(before));
    }
}

fn differs(a: &Project, b: &Project) -> bool {
    let (a, b) = (Snapshot::of(a), Snapshot::of(b));
    a.segments != b.segments || a.summary != b.summary || a.actions != b.actions
}

type Stacks = Mutex<HashMap<Uuid, Stack>>;

/// Taken after the library's lock, never before.
fn stacks() -> MutexGuard<'static, HashMap<Uuid, Stack>> {
    static STACKS: OnceLock<Stacks> = OnceLock::new();
    STACKS
        .get_or_init(Stacks::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

// MARK: Pure steps (the commands below add the manager, the revision, learning)

fn list(library: &Library, query: &LibraryQuery) -> Vec<LibraryItem> {
    let sort = match query.sort {
        LibrarySort::Modified => Sort::Modified,
        LibrarySort::Created => Sort::Created,
        LibrarySort::Title => Sort::Title,
    };
    library
        .filter(
            query.search.as_deref().unwrap_or(""),
            query.favorites_only,
            query.tag.as_deref(),
            sort,
        )
        .into_iter()
        .filter(|p| query.kind.is_none_or(|kind| kind_of(p) == kind))
        .map(item)
        .collect()
}

fn open(library: &Library, id: Uuid) -> ApiResult<ProjectDetail> {
    let project = library.get(id).ok_or_else(|| not_found(id))?;
    let mut stacks = stacks();
    let stack = stacks.entry(id).or_default();
    Ok(detail(project, !stack.levels.is_empty()))
}

fn edit_error(error: editing::EditError) -> ApiError {
    invalid(error.to_string())
}

fn out_of_range(index: usize, len: usize) -> ApiError {
    edit_error(editing::EditError::SegmentOutOfRange { index, len })
}

/// The contract's edit as steps of the core's: one or several `apply`, one
/// undo level. Nothing is reimplemented here.
fn steps(project: &Project, op: &EditOp) -> ApiResult<Vec<editing::EditOp>> {
    use editing::{Edge, EditOp as Core};
    let segments = &project.segments;
    let at = |index: u32| -> ApiResult<(usize, &Segment)> {
        let index = index as usize;
        segments
            .get(index)
            .map(|s| (index, s))
            .ok_or_else(|| out_of_range(index, segments.len()))
    };
    Ok(match op {
        EditOp::SetText { index, text } => {
            if text.trim().is_empty() {
                return Err(invalid(
                    "A segment's text cannot be empty: delete it instead",
                ));
            }
            vec![Core::SetText {
                index: *index as usize,
                text: text.clone(),
            }]
        }
        EditOp::MergeWithNext { index } => vec![Core::Merge {
            index: *index as usize,
        }],
        EditOp::Split { index, at_char } => vec![Core::Split {
            index: *index as usize,
            at: *at_char as usize,
        }],
        EditOp::SetSpeaker { index, speaker } => vec![Core::SetSpeaker {
            index: *index as usize,
            speaker: speaker.clone(),
        }],
        EditOp::RenameSpeaker { from, to } => vec![Core::RenameSpeaker {
            old: from.clone(),
            new: to.clone(),
        }],
        EditOp::DeleteSegment { index } => vec![Core::Delete {
            index: *index as usize,
        }],
        EditOp::DeleteMatching { index } => vec![Core::DeleteOccurrences {
            index: *index as usize,
        }],
        EditOp::SetFavorite { index, favorite } => {
            let (index, segment) = at(*index)?;
            if segment.favorite == *favorite {
                Vec::new()
            } else {
                vec![Core::ToggleFavorite { index }]
            }
        }
        EditOp::InsertAfter { index } => vec![Core::InsertAfter {
            index: *index as usize,
        }],
        EditOp::SetBounds {
            index,
            start_ms,
            end_ms,
        } => {
            let (index, segment) = at(*index)?;
            let end = (*end_ms).max(0);
            let start = (*start_ms).clamp(0, end);
            let start_op = Core::Adjust {
                index,
                edge: Edge::Start,
                ms: start.saturating_sub(segment.start),
            };
            let end_op = Core::Adjust {
                index,
                edge: Edge::End,
                ms: end.saturating_sub(segment.end),
            };
            // `Adjust` holds the start below the end: move the end first
            // when the new start lies beyond the old end.
            if start > segment.end {
                vec![end_op, start_op]
            } else {
                vec![start_op, end_op]
            }
        }
        EditOp::ShiftAll { delta_ms } => vec![Core::Shift { ms: *delta_ms }],
        EditOp::ReplaceAll { find, replace } => {
            let found: usize = segments
                .iter()
                .map(|s| editing::occurrences(find, &s.text))
                .sum();
            if found == 0 {
                return Err(invalid(format!(
                    "Nothing to replace: \"{find}\" is not found"
                )));
            }
            vec![Core::ReplaceAll {
                find: find.clone(),
                replace: replace.clone(),
            }]
        }
        EditOp::MergeIntoSentences => vec![Core::MergeSentences],
        EditOp::Clean => vec![Core::Clean],
    })
}

/// One edit: applied, saved, then (only then) put on the stack.
fn edit_in(
    library: &mut Library,
    id: Uuid,
    op: &EditOp,
    now: DateTime<Utc>,
) -> ApiResult<(Project, ProjectDetail)> {
    let mut stacks = stacks();
    let stack = stacks.get_mut(&id).ok_or_else(|| not_open(id))?;
    let before = library.get(id).cloned().ok_or_else(|| not_found(id))?;
    let mut after = before.clone();
    for step in steps(&before, op)? {
        after = editing::apply(&after, &step).map_err(edit_error)?;
    }
    // Keystrokes in one segment are one level, as the core's `History`.
    let typed = match op {
        EditOp::SetText { index, text } if !text.contains(['\n', '\r']) => Some(*index as usize),
        _ => None,
    };
    if !differs(&before, &after) {
        if typed.is_none() {
            stack.typing = None;
        }
        return Ok((before.clone(), detail(&before, !stack.levels.is_empty())));
    }
    after.modified = now;
    library.save(after.clone()).map_err(io_error)?;
    if typed.is_none() || typed != stack.typing {
        stack.push(&before);
    }
    stack.typing = typed;
    let view = detail(&after, true);
    Ok((after, view))
}

fn undo_in(
    library: &mut Library,
    id: Uuid,
    now: DateTime<Utc>,
) -> ApiResult<(Project, ProjectDetail)> {
    let mut stacks = stacks();
    let stack = stacks.get_mut(&id).ok_or_else(|| not_open(id))?;
    let mut project = library.get(id).cloned().ok_or_else(|| not_found(id))?;
    let snapshot = stack
        .levels
        .pop_back()
        .ok_or_else(|| invalid("Nothing to undo"))?;
    snapshot.clone().restore(&mut project);
    project.modified = now;
    if let Err(error) = library.save(project.clone()) {
        stack.levels.push_back(snapshot);
        return Err(io_error(error));
    }
    stack.typing = None;
    let view = detail(&project, !stack.levels.is_empty());
    Ok((project, view))
}

/// Tags kept per project, and characters per tag. The Mac sets no bound;
/// these keep a pasted blob out of the files.
const MAX_TAGS: usize = 50;
const MAX_TAG_CHARS: usize = 100;

fn tags_in(library: &mut Library, id: Uuid, tags: &[String]) -> ApiResult<Vec<String>> {
    if tags.len() > MAX_TAGS {
        return Err(invalid(format!("At most {MAX_TAGS} tags per project")));
    }
    if tags
        .iter()
        .any(|t| t.trim().chars().count() > MAX_TAG_CHARS)
    {
        return Err(invalid(format!(
            "A tag has at most {MAX_TAG_CHARS} characters"
        )));
    }
    if library.get(id).is_none() {
        return Err(not_found(id));
    }
    library.set_tags(id, tags).map_err(io_error)?;
    Ok(library
        .get(id)
        .and_then(|p| p.tags.clone())
        .unwrap_or_default())
}

/// The project's media, which must still be there.
fn source_file(library: &Library, id: Uuid) -> ApiResult<PathBuf> {
    let project = library.get(id).ok_or_else(|| not_found(id))?;
    let path = project
        .source
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| ApiError::new(ApiErrorCode::Io, "The project has no media"))?;
    if !path.is_file() {
        return Err(ApiError::new(
            ApiErrorCode::Io,
            format!("The media {} is gone", path.display()),
        ));
    }
    Ok(path)
}

/// New segments from outside the editor; the state before goes on the stack
/// when the project is open.
fn replace_in(
    library: &mut Library,
    id: Uuid,
    segments: Vec<Segment>,
    now: DateTime<Utc>,
) -> ApiResult<Project> {
    let before = library.get(id).cloned().ok_or_else(|| not_found(id))?;
    let mut project = before.clone();
    project.segments = segments;
    project.modified = now;
    library.save(project.clone()).map_err(io_error)?;
    if let Some(stack) = stacks().get_mut(&id) {
        stack.push(&before);
        stack.typing = None;
    }
    Ok(project)
}

// MARK: Commands

/// The projects that match, in the query's order.
#[tauri::command]
#[specta::specta]
pub fn list_library(meetings: Meetings<'_>, query: LibraryQuery) -> ApiResult<Vec<LibraryItem>> {
    Ok(list(&meetings.library(), &query))
}

/// Opens a project for reading and editing, with an empty undo stack. Opening
/// one that is already open keeps its stack. `NotFound`; `Busy` while it is
/// a meeting still being processed.
#[tauri::command]
#[specta::specta]
pub fn open_project(meetings: Meetings<'_>, id: String) -> ApiResult<ProjectDetail> {
    let id = parse_id(&id)?;
    ensure_idle(&meetings, id)?;
    open(&meetings.library(), id)
}

/// Drops the project's undo stack. Unknown or closed ids are fine.
#[tauri::command]
#[specta::specta]
pub fn close_project(id: String) -> ApiResult<()> {
    stacks().remove(&parse_id(&id)?);
    Ok(())
}

/// Applies one edit, saves the project and returns it. The state before goes
/// on the undo stack. `NotFound` when the project is not open;
/// `InvalidInput`; `Busy` while the project is being transcribed or
/// summarized; `Io` when the save fails (the edit is then not applied).
#[tauri::command]
#[specta::specta]
pub fn edit_project(
    app: AppHandle,
    meetings: Meetings<'_>,
    id: String,
    op: EditOp,
) -> ApiResult<ProjectDetail> {
    let id = parse_id(&id)?;
    ensure_idle(&meetings, id)?;
    let (saved, view) = edit_in(&mut meetings.library(), id, &op, now())?;
    meetings.touch_library();
    voices::learn_from_project(&app, &saved);
    Ok(view)
}

/// Takes back the last edit, saves and returns the project. `NotFound` when
/// the project is not open; `InvalidInput` when there is nothing to undo.
#[tauri::command]
#[specta::specta]
pub fn undo_project(
    app: AppHandle,
    meetings: Meetings<'_>,
    id: String,
) -> ApiResult<ProjectDetail> {
    let id = parse_id(&id)?;
    ensure_idle(&meetings, id)?;
    let (saved, view) = undo_in(&mut meetings.library(), id, now())?;
    meetings.touch_library();
    voices::learn_from_project(&app, &saved);
    Ok(view)
}

/// Replaces the project's tags and returns them as kept: trimmed, without
/// duplicates up to case and accents, a tag already in use keeping its
/// spelling. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn set_project_tags(
    meetings: Meetings<'_>,
    id: String,
    tags: Vec<String>,
) -> ApiResult<Vec<String>> {
    let id = parse_id(&id)?;
    let kept = tags_in(&mut meetings.library(), id, &tags)?;
    meetings.touch_library();
    Ok(kept)
}

/// Every tag in use in the library, in alphabetical order.
#[tauri::command]
#[specta::specta]
pub fn list_library_tags(meetings: Meetings<'_>) -> ApiResult<Vec<String>> {
    Ok(meetings.library().tags())
}

/// Shows the project's media (a meeting's first track) in the file manager.
/// `NotFound`; `Io` when the file is gone.
#[tauri::command]
#[specta::specta]
pub fn reveal_project_source(app: AppHandle, meetings: Meetings<'_>, id: String) -> ApiResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let id = parse_id(&id)?;
    let path = source_file(&meetings.library(), id)?;
    app.opener().reveal_item_in_dir(&path).map_err(|e| {
        // Not the path: a media's name may say what the meeting was.
        log::error!("reveal of the source of {id} failed: {e}");
        ApiError::new(ApiErrorCode::Io, format!("Could not show the file: {e}"))
    })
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
    let id = parse_id(id)?;
    let meetings = app.state::<Arc<MeetingManager>>();
    let saved = replace_in(&mut meetings.library(), id, segments, now())?;
    meetings.touch_library();
    voices::learn_from_project(app, &saved);
    Ok(())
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

    // MARK: Library fixtures

    use chrono::TimeZone;

    fn at(day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, 9, 0, 0).unwrap()
    }

    fn project(title: &str, texts: &[&str], day: u32) -> Project {
        let mut p = Project::new(title, "fr", at(day));
        p.segments = texts
            .iter()
            .enumerate()
            .map(|(i, t)| Segment::new(*t, i as i64 * 1000, i as i64 * 1000 + 900))
            .collect();
        p
    }

    fn library_with(projects: Vec<Project>) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        for p in projects {
            library.save(p).unwrap();
        }
        (dir, library)
    }

    fn query(search: &str) -> LibraryQuery {
        LibraryQuery {
            search: Some(search.into()),
            ..LibraryQuery::default()
        }
    }

    #[test]
    fn the_list_searches_without_case_or_accents_and_filters() {
        let mut meeting = project("Revue", &["Le budget passe"], 2);
        meeting.meeting = Some(murmur_core::MeetingInfo::new(at(2)));
        let mut file = project("Interview", &["Un café, merci"], 3);
        file.segments[0].favorite = true;
        file.source = Some("/x/media/entretien.mp4".into());
        let (_dir, mut lib) = library_with(vec![meeting.clone(), file.clone()]);
        lib.set_tags(file.id, &["Budget"]).unwrap();

        let ids = |q: &LibraryQuery| {
            list(&lib, q)
                .into_iter()
                .map(|i| i.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&query("CAFE")), ["Interview"]);
        assert_eq!(ids(&query("budget")), ["Interview", "Revue"]);
        assert_eq!(ids(&query("")), ["Interview", "Revue"]);
        let by_kind = LibraryQuery {
            kind: Some(ProjectKind::Meeting),
            ..LibraryQuery::default()
        };
        assert_eq!(ids(&by_kind), ["Revue"]);
        let favorites = LibraryQuery {
            favorites_only: true,
            ..LibraryQuery::default()
        };
        assert_eq!(ids(&favorites), ["Interview"]);
        let by_title = LibraryQuery {
            sort: LibrarySort::Title,
            ..LibraryQuery::default()
        };
        assert_eq!(ids(&by_title), ["Interview", "Revue"]);
        let row = &list(&lib, &query("café"))[0];
        assert_eq!(row.source_name.as_deref(), Some("entretien.mp4"));
        assert_eq!((row.favorites, row.word_count), (1, 3));
        assert_eq!(row.tags, ["Budget"]);
    }

    #[test]
    fn an_id_is_a_uuid_and_never_a_path() {
        assert!(parse_id("../../etc/passwd").is_err());
        assert!(parse_id("").is_err());
        assert_eq!(
            parse_id("../x").unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
        assert!(parse_id(&Uuid::new_v4().to_string()).is_ok());
    }

    #[test]
    fn opening_keeps_the_stack_and_closing_drops_it() {
        let p = project("Note", &["a"], 1);
        let id = p.id;
        let (_dir, lib) = library_with(vec![p]);
        let opened = open(&lib, id).unwrap();
        assert!(!opened.can_undo);
        stacks()
            .get_mut(&id)
            .unwrap()
            .push(&project("x", &["z"], 1));
        assert!(open(&lib, id).unwrap().can_undo);
        close_project(id.to_string()).unwrap();
        close_project(id.to_string()).unwrap();
        assert!(!open(&lib, id).unwrap().can_undo);
        assert_eq!(
            open(&lib, Uuid::new_v4()).unwrap_err().code,
            ApiErrorCode::NotFound
        );
        close_project(id.to_string()).unwrap();
    }

    // MARK: Editing

    fn opened(texts: &[&str]) -> (tempfile::TempDir, Library, Uuid) {
        let p = project("Note", texts, 1);
        let id = p.id;
        let (dir, lib) = library_with(vec![p]);
        open(&lib, id).unwrap();
        (dir, lib, id)
    }

    fn set_text(index: u32, text: &str) -> EditOp {
        EditOp::SetText {
            index,
            text: text.into(),
        }
    }

    #[test]
    fn an_edit_then_an_undo_give_back_the_original_file() {
        let (_dir, mut lib, id) = opened(&["un", "deux"]);
        let file = lib.file(id);
        let original = std::fs::read(&file).unwrap();
        let modified = lib.get(id).unwrap().modified;
        let (_, view) = edit_in(&mut lib, id, &EditOp::DeleteSegment { index: 0 }, at(9)).unwrap();
        assert_eq!(view.segments.len(), 1);
        assert!(view.can_undo);
        assert_ne!(std::fs::read(&file).unwrap(), original);
        let (_, view) = undo_in(&mut lib, id, modified).unwrap();
        assert_eq!(view.segments.len(), 2);
        assert!(!view.can_undo);
        assert_eq!(std::fs::read(&file).unwrap(), original);
        assert_eq!(
            undo_in(&mut lib, id, at(9)).unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
        close_project(id.to_string()).unwrap();
    }

    #[test]
    fn the_stack_keeps_a_hundred_levels() {
        let (_dir, mut lib, id) = opened(&["0"]);
        for n in 1..=101 {
            edit_in(&mut lib, id, &EditOp::InsertAfter { index: 0 }, at(2)).unwrap();
            assert_eq!(lib.get(id).unwrap().segments.len(), n + 1);
        }
        for _ in 0..100 {
            undo_in(&mut lib, id, at(3)).unwrap();
        }
        assert_eq!(lib.get(id).unwrap().segments.len(), 2);
        assert!(undo_in(&mut lib, id, at(3)).is_err());
        close_project(id.to_string()).unwrap();
    }

    #[test]
    fn a_failed_edit_writes_nothing_and_stacks_nothing() {
        let (_dir, mut lib, id) = opened(&["un", "deux"]);
        let file = lib.file(id);
        let original = std::fs::read(&file).unwrap();
        for op in [
            EditOp::DeleteSegment { index: 5 },
            EditOp::MergeWithNext { index: 1 },
            EditOp::Split {
                index: 0,
                at_char: 99,
            },
            EditOp::SetBounds {
                index: 7,
                start_ms: 0,
                end_ms: 1,
            },
            EditOp::SetFavorite {
                index: 7,
                favorite: true,
            },
            EditOp::ReplaceAll {
                find: "absent".into(),
                replace: "x".into(),
            },
            set_text(0, "  "),
        ] {
            let error = edit_in(&mut lib, id, &op, at(9)).unwrap_err();
            assert_eq!(error.code, ApiErrorCode::InvalidInput, "{op:?}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), original);
        assert!(!open(&lib, id).unwrap().can_undo);
        let unopened = Uuid::new_v4();
        assert_eq!(
            edit_in(&mut lib, unopened, &EditOp::Clean, at(9))
                .unwrap_err()
                .code,
            ApiErrorCode::NotFound
        );
        close_project(id.to_string()).unwrap();
    }

    #[test]
    fn keystrokes_in_one_segment_are_one_undo_step() {
        let (_dir, mut lib, id) = opened(&["un", "deux"]);
        for text in ["u", "un ", "un x"] {
            edit_in(&mut lib, id, &set_text(0, text), at(2)).unwrap();
        }
        edit_in(&mut lib, id, &set_text(1, "d"), at(2)).unwrap();
        undo_in(&mut lib, id, at(3)).unwrap();
        undo_in(&mut lib, id, at(3)).unwrap();
        assert_eq!(lib.get(id).unwrap().segments[0].text, "un");
        assert!(undo_in(&mut lib, id, at(3)).is_err());
        close_project(id.to_string()).unwrap();
    }

    #[test]
    fn bounds_and_favorite_map_onto_the_core_edits() {
        let (_dir, mut lib, id) = opened(&["un"]);
        let bounds = |start_ms, end_ms| EditOp::SetBounds {
            index: 0,
            start_ms,
            end_ms,
        };
        // Start beyond the old end (900): the end must move first.
        let (_, v) = edit_in(&mut lib, id, &bounds(2000, 3000), at(2)).unwrap();
        assert_eq!((v.segments[0].start_ms, v.segments[0].end_ms), (2000, 3000));
        let (_, v) = edit_in(&mut lib, id, &bounds(-5, 100), at(2)).unwrap();
        assert_eq!((v.segments[0].start_ms, v.segments[0].end_ms), (0, 100));
        let fav = EditOp::SetFavorite {
            index: 0,
            favorite: true,
        };
        assert!(edit_in(&mut lib, id, &fav, at(2)).unwrap().1.segments[0].favorite);
        let levels = stacks().get(&id).unwrap().levels.len();
        edit_in(&mut lib, id, &fav, at(2)).unwrap();
        assert_eq!(stacks().get(&id).unwrap().levels.len(), levels);
        close_project(id.to_string()).unwrap();
    }

    #[test]
    fn renaming_a_numbered_voice_undoes_with_its_summary() {
        let mut p = project("Revue", &["bonjour"], 1);
        p.segments[0].speaker = Some("Intervenant 1".into());
        p.summary = Some("Intervenant 1 propose un plan".into());
        let id = p.id;
        let (_dir, mut lib) = library_with(vec![p]);
        open(&lib, id).unwrap();
        let rename = EditOp::RenameSpeaker {
            from: "Intervenant 1".into(),
            to: "Lea".into(),
        };
        let (_, v) = edit_in(&mut lib, id, &rename, at(2)).unwrap();
        assert_eq!(v.summary.as_deref(), Some("Lea propose un plan"));
        let (_, v) = undo_in(&mut lib, id, at(3)).unwrap();
        assert_eq!(v.summary.as_deref(), Some("Intervenant 1 propose un plan"));
        assert_eq!(v.speakers, ["Intervenant 1"]);
        close_project(id.to_string()).unwrap();
    }

    // MARK: Tags, media, outside replacement

    #[test]
    fn tags_are_cleaned_bounded_and_keep_a_known_spelling() {
        let a = project("A", &["x"], 1);
        let b = project("B", &["y"], 2);
        let (a_id, b_id) = (a.id, b.id);
        let (_dir, mut lib) = library_with(vec![a, b]);
        let tags = |l: &mut Library, id, t: &[&str]| {
            tags_in(l, id, &t.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            tags(&mut lib, a_id, &[" Budget ", "budget", ""]).unwrap(),
            ["Budget"]
        );
        assert_eq!(
            tags(&mut lib, b_id, &["BUDGET", "Café"]).unwrap(),
            ["Budget", "Café"]
        );
        assert_eq!(lib.tags(), ["Budget", "Café"]);
        assert!(tags(&mut lib, b_id, &[]).unwrap().is_empty());
        let long = "x".repeat(MAX_TAG_CHARS + 1);
        assert_eq!(
            tags(&mut lib, a_id, &[&long]).unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
        let many: Vec<String> = (0..=MAX_TAGS).map(|n| n.to_string()).collect();
        assert!(tags_in(&mut lib, a_id, &many).is_err());
        assert_eq!(
            lib.get(a_id).unwrap().tags.as_deref(),
            Some(&["Budget".to_string()][..])
        );
        assert_eq!(
            tags(&mut lib, Uuid::new_v4(), &["z"]).unwrap_err().code,
            ApiErrorCode::NotFound
        );
    }

    #[test]
    fn the_media_must_still_be_there() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("entretien.mp4");
        let mut p = project("A", &["x"], 1);
        p.source = Some(media.to_string_lossy().into_owned());
        let id = p.id;
        let (_d, lib) = library_with(vec![p]);
        assert_eq!(source_file(&lib, id).unwrap_err().code, ApiErrorCode::Io);
        std::fs::write(&media, b"x").unwrap();
        assert_eq!(source_file(&lib, id).unwrap(), media);
        assert_eq!(
            source_file(&lib, Uuid::new_v4()).unwrap_err().code,
            ApiErrorCode::NotFound
        );
    }

    #[test]
    fn an_outside_replacement_is_undone_like_an_edit() {
        let (_dir, mut lib, id) = opened(&["un", "deux"]);
        let new = vec![Segment::new("seul", 0, 10)];
        replace_in(&mut lib, id, new.clone(), at(5)).unwrap();
        assert_eq!(lib.get(id).unwrap().segments, new);
        let (_, v) = undo_in(&mut lib, id, at(6)).unwrap();
        assert_eq!(v.segments.len(), 2);
        close_project(id.to_string()).unwrap();
        // Closed: saved, nothing stacked.
        replace_in(&mut lib, id, new, at(7)).unwrap();
        assert!(stacks().get(&id).is_none());
    }
}
