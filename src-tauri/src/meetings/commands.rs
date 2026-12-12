//! klythi: what the interface asks of the meetings.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{SubsecRound, Utc};
use klythi_core::export::{self, ExportOptions, Format};
use klythi_core::library::Sort;
use klythi_core::summary::Template;
use klythi_core::{actions, MeetingInfo, Project, Segment};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, State};
use uuid::Uuid;

use super::recorder::{ME, OTHERS};
use super::{MeetingManager, MeetingsState};
use crate::settings;

type Meetings<'a> = State<'a, Arc<MeetingManager>>;

#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingListItem {
    pub id: String,
    pub title: String,
    /// RFC 3339, UTC.
    pub started_at: String,
    pub duration_secs: Option<f64>,
    pub has_summary: bool,
    pub actions_left: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Type)]
pub struct MeetingSegmentView {
    /// A named voice, or the track ("Moi", "Autres"); `None` for a lone track.
    pub speaker: Option<String>,
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingActionView {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingTrackFile {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Type)]
pub struct MeetingDetail {
    pub id: String,
    pub title: String,
    pub started_at: String,
    pub duration_secs: Option<f64>,
    pub language: String,
    pub template: String,
    pub summary: Option<String>,
    pub actions: Vec<MeetingActionView>,
    pub segments: Vec<MeetingSegmentView>,
    /// The audio still on disk.
    pub tracks: Vec<MeetingTrackFile>,
}

fn parse_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| format!("Not a meeting id: {id}"))
}

fn meeting_of(project: &Project) -> MeetingInfo {
    project
        .meeting
        .clone()
        .unwrap_or_else(|| MeetingInfo::new(project.created))
}

/// A segment as shown: its voice apart from its text. A segment without a
/// named voice carries its track as a prefix of its text.
fn view(segment: &Segment) -> MeetingSegmentView {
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
    MeetingSegmentView {
        speaker,
        text,
        start_ms: segment.start,
        end_ms: segment.end,
    }
}

/// The tracks of the recording `source` belongs to that are still on disk:
/// `<stamp>/autres/<stamp>.wav` and `<stamp>/moi/<stamp>.wav`.
fn tracks_of(source: Option<&str>) -> Vec<MeetingTrackFile> {
    let Some(source) = source.map(Path::new) else {
        return Vec::new();
    };
    let (Some(name), Some(recording)) =
        (source.file_name(), source.parent().and_then(Path::parent))
    else {
        return Vec::new();
    };
    [OTHERS, ME]
        .iter()
        .filter_map(|label| {
            let path: PathBuf = recording.join(label.to_lowercase()).join(name);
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

fn detail(project: &Project) -> MeetingDetail {
    let meeting = meeting_of(project);
    MeetingDetail {
        id: project.id.to_string(),
        title: project.title.clone(),
        started_at: meeting.start.to_rfc3339(),
        duration_secs: project.audio_duration,
        language: project.language.clone(),
        template: meeting.template.clone(),
        summary: project.summary.clone(),
        actions: meeting
            .actions
            .iter()
            .map(|action| MeetingActionView {
                text: action.text.clone(),
                done: action.done,
            })
            .collect(),
        segments: project.segments.iter().map(view).collect(),
        tracks: tracks_of(project.source.as_deref()),
    }
}

/// Changes one meeting and saves it.
fn update(
    meetings: &MeetingManager,
    id: &str,
    change: impl FnOnce(&mut Project) -> Result<(), String>,
) -> Result<MeetingDetail, String> {
    let id = parse_id(id)?;
    let mut project = meetings
        .library()
        .get(id)
        .cloned()
        .ok_or("This meeting is no longer in the library")?;
    change(&mut project)?;
    project.modified = Utc::now().trunc_subsecs(0);
    let view = detail(&project);
    meetings
        .library()
        .save(project.clone())
        .map_err(|e| e.to_string())?;
    meetings.touch_library();
    // A voice named here is learned (`rename_meeting_speaker`, contract).
    crate::api::voices::learn_from_project(&meetings.app, &project);
    Ok(view)
}

#[tauri::command]
#[specta::specta]
pub fn get_meetings_state(meetings: Meetings<'_>) -> MeetingsState {
    meetings.state()
}

#[tauri::command]
#[specta::specta]
pub async fn start_meeting_recording(
    meetings: Meetings<'_>,
    title: Option<String>,
) -> Result<(), String> {
    let meetings = Arc::clone(&meetings);
    // Opening the devices can take seconds.
    tauri::async_runtime::spawn_blocking(move || meetings.start(title.unwrap_or_default()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn stop_meeting_recording(meetings: Meetings<'_>) -> Result<(), String> {
    let meetings = Arc::clone(&meetings);
    tauri::async_runtime::spawn_blocking(move || meetings.stop())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// The meetings of the library, the latest first. `query` searches titles,
/// tags and what was said.
#[tauri::command]
#[specta::specta]
pub fn list_meetings(meetings: Meetings<'_>, query: String) -> Vec<MeetingListItem> {
    let library = meetings.library();
    let mut found: Vec<&Project> = library
        .filter(&query, false, None, Sort::Modified)
        .into_iter()
        .filter(|project| project.meeting.is_some())
        .collect();
    found.sort_by_key(|project| std::cmp::Reverse(meeting_of(project).start));
    found
        .into_iter()
        .map(|project| {
            let meeting = meeting_of(project);
            MeetingListItem {
                id: project.id.to_string(),
                title: project.title.clone(),
                started_at: meeting.start.to_rfc3339(),
                duration_secs: project.audio_duration,
                has_summary: project.summary.is_some(),
                actions_left: meeting.actions.iter().filter(|action| !action.done).count() as u32,
            }
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub fn get_meeting(meetings: Meetings<'_>, id: String) -> Result<MeetingDetail, String> {
    let id = parse_id(&id)?;
    meetings
        .library()
        .get(id)
        .map(detail)
        .ok_or_else(|| "This meeting is no longer in the library".to_string())
}

#[tauri::command]
#[specta::specta]
pub fn rename_meeting(meetings: Meetings<'_>, id: String, title: String) -> Result<(), String> {
    let id = parse_id(&id)?;
    let title = title.trim();
    if title.is_empty() {
        return Err("A meeting needs a name".into());
    }
    meetings
        .library()
        .rename(id, title)
        .map_err(|e| e.to_string())?;
    meetings.touch_library();
    Ok(())
}

/// Moves the meeting's file to the library's `corbeille` folder. Its audio
/// stays where it was recorded.
#[tauri::command]
#[specta::specta]
pub fn delete_meeting(meetings: Meetings<'_>, id: String) -> Result<(), String> {
    let id = parse_id(&id)?;
    meetings.library().delete(id).map_err(|e| e.to_string())?;
    meetings.touch_library();
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_meeting_action_done(
    meetings: Meetings<'_>,
    id: String,
    index: u32,
    done: bool,
) -> Result<MeetingDetail, String> {
    update(&meetings, &id, |project| {
        let action = project
            .meeting
            .as_mut()
            .and_then(|meeting| meeting.actions.get_mut(index as usize))
            .ok_or("This action no longer exists")?;
        action.done = done;
        Ok(())
    })
}

/// Names a voice everywhere it speaks: the transcript, the summary and the
/// actions. Naming a whole track ("Autres") turns its prefix into the name.
#[tauri::command]
#[specta::specta]
pub fn rename_meeting_speaker(
    meetings: Meetings<'_>,
    id: String,
    from: String,
    to: String,
) -> Result<MeetingDetail, String> {
    let to = to.trim().to_string();
    if to.is_empty() || to.contains(" : ") {
        return Err("A voice needs a plain name".into());
    }
    update(&meetings, &id, |project| {
        let prefix = format!("{from} : ");
        for segment in &mut project.segments {
            if segment.speaker.is_none() {
                if let Some(text) = segment.text.strip_prefix(&prefix) {
                    segment.text = text.to_string();
                    segment.speaker = Some(from.clone());
                }
            }
        }
        actions::rename_speaker(project, &from, &to);
        Ok(())
    })
}

/// Queues a summary of the meeting, in `template` or the one it has.
#[tauri::command]
#[specta::specta]
pub fn summarize_meeting(
    app: AppHandle,
    meetings: Meetings<'_>,
    id: String,
    template: Option<String>,
) -> Result<(), String> {
    let id = parse_id(&id)?;
    if !crate::api::text_model::usable(&app) {
        return Err("no_text_model".into());
    }
    let template = template
        .or_else(|| {
            meetings
                .library()
                .get(id)
                .map(|project| meeting_of(project).template)
        })
        .and_then(|raw| Template::parse(&raw))
        .unwrap_or(Template::Decisions);
    meetings
        .summarize_again(id, template)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn retry_meeting_job(meetings: Meetings<'_>, id: String) -> Result<(), String> {
    meetings.retry(&id).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn dismiss_meeting_job(meetings: Meetings<'_>, id: String) {
    meetings.dismiss(&id);
}

/// The meeting as text in `format`: `md` is the whole report (summary,
/// notes, transcript); `txt`, `srt`, `vtt`, `csv`, `html` are the transcript
/// with its voices.
fn exported(project: &Project, format: &str) -> Result<String, String> {
    let transcript = |format: Format, timestamps: bool| {
        let options = ExportOptions {
            timestamps,
            ..ExportOptions::default()
        };
        export::text(&export::with_speakers(&project.segments), format, &options)
    };
    Ok(match format {
        "md" => export::meeting_markdown(
            project,
            &project.title,
            &meeting_of(project),
            &chrono::Local,
        ),
        "txt" => transcript(Format::Txt, true),
        "srt" => transcript(Format::Srt, false),
        "vtt" => transcript(Format::Vtt, false),
        "csv" => transcript(Format::Csv, false),
        "html" => transcript(Format::Html, false),
        other => return Err(format!("Unknown export format: {other}")),
    })
}

/// The meeting's text in `format`, for the clipboard.
#[tauri::command]
#[specta::specta]
pub fn meeting_text(meetings: Meetings<'_>, id: String, format: String) -> Result<String, String> {
    let id = parse_id(&id)?;
    let library = meetings.library();
    let project = library
        .get(id)
        .ok_or("This meeting is no longer in the library")?;
    exported(project, &format)
}

/// Writes the meeting to `path`, which the user picked in a save dialog.
#[tauri::command]
#[specta::specta]
pub fn export_meeting(
    meetings: Meetings<'_>,
    id: String,
    format: String,
    path: String,
) -> Result<(), String> {
    let id = parse_id(&id)?;
    let text = {
        let library = meetings.library();
        let project = library
            .get(id)
            .ok_or("This meeting is no longer in the library")?;
        exported(project, &format)?
    };
    std::fs::write(&path, text).map_err(|e| format!("Failed to write {path}: {e}"))
}

/// A file name for the meeting's export, without its extension.
#[tauri::command]
#[specta::specta]
pub fn meeting_file_name(meetings: Meetings<'_>, id: String) -> Result<String, String> {
    let id = parse_id(&id)?;
    let library = meetings.library();
    let project = library
        .get(id)
        .ok_or("This meeting is no longer in the library")?;
    let name =
        export::markdown_file_name(&project.title, meeting_of(project).start, &chrono::Local);
    Ok(name.trim_end_matches(".md").to_string())
}

/// Shows the folder the meetings' audio is recorded in.
#[tauri::command]
#[specta::specta]
pub fn open_meeting_recordings_folder(
    app: AppHandle,
    meetings: Meetings<'_>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = meetings.recordings_dir();
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<String>)
        .map_err(|e| format!("Failed to open the recordings folder: {e}"))
}

#[tauri::command]
#[specta::specta]
pub fn change_meeting_template_setting(app: AppHandle, template: String) -> Result<(), String> {
    let template = Template::parse(&template).ok_or("Unknown summary template")?;
    let mut settings = settings::get_settings(&app);
    settings.meeting_template = template.as_str().to_string();
    settings::write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_meeting_notes_dir_setting(app: AppHandle, dir: Option<String>) -> Result<(), String> {
    let dir = dir
        .map(|dir| dir.trim().to_string())
        .filter(|dir| !dir.is_empty());
    if let Some(dir) = &dir {
        if !Path::new(dir).is_dir() {
            return Err(format!("Not a folder: {dir}"));
        }
    }
    let mut settings = settings::get_settings(&app);
    settings.meeting_notes_dir = dir;
    settings::write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_meeting_auto_summary_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut settings = settings::get_settings(&app);
    settings.meeting_auto_summary = enabled;
    settings::write_settings(&app, settings);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_shows_its_voice_apart_from_its_text() {
        let shown = |segment: &Segment| {
            let view = view(segment);
            (view.speaker, view.text)
        };
        assert_eq!(
            shown(&Segment::new("Moi : Bonjour.", 0, 1)),
            (Some("Moi".into()), "Bonjour.".into())
        );
        assert_eq!(
            shown(&Segment::new("Autres : On y va ?", 0, 1)),
            (Some("Autres".into()), "On y va ?".into())
        );
        let mut named = Segment::new("Moi : c'est ce qu'elle a dit.", 0, 1);
        named.speaker = Some("Camille".into());
        assert_eq!(
            shown(&named),
            (
                Some("Camille".into()),
                "Moi : c'est ce qu'elle a dit.".into()
            )
        );
        assert_eq!(
            shown(&Segment::new("Une piste seule.", 0, 1)),
            (None, "Une piste seule.".into())
        );
    }

    #[test]
    fn tracks_are_found_next_to_the_first_one() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = "2026-11-27_10-00-00";
        for label in ["autres", "moi"] {
            let folder = dir.path().join(stamp).join(label);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{stamp}.wav")), b"x").unwrap();
        }
        let source = dir
            .path()
            .join(stamp)
            .join("autres")
            .join(format!("{stamp}.wav"));
        let found = tracks_of(Some(&source.to_string_lossy()));
        let labels: Vec<&str> = found.iter().map(|track| track.label.as_str()).collect();
        assert_eq!(labels, vec!["Autres", "Moi"]);
        assert!(tracks_of(None).is_empty());
    }
}
