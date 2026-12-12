// Filled by workstream L (library, editor, files, exports).

//! Exports of a library project. `klythi_core::export` already writes txt,
//! md, srt, vtt, json, csv, html and the custom format `perso`
//! (`export::text`, `export::json`, `export::meeting_markdown`,
//! `export::write_new`); docx is the one format to write here. The Mac's pdf
//! and avid are left out. As on the Mac, a segment with a speaker always
//! starts with "Name : " (`export::with_speakers`), and the layout options are
//! one saved preference (`FileSettings::export_options`) that the screen
//! passes back.
//!
//! To retire once the screens use this file: `meetings::commands`'
//! `meeting_text`, `export_meeting` and `meeting_file_name`, which take the
//! format as a bare string, no options, and know neither json nor docx.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use klythi_core::export as core;
use klythi_core::{DetailedSegment, Project};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use uuid::Uuid;

use super::{ApiError, ApiErrorCode, ApiResult};
use crate::meetings::MeetingManager;

/// The export formats of the menus, with the Mac's raw values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Txt,
    /// For a meeting: the whole report (title, date, summary, notes,
    /// transcript), as `klythi_core::export::meeting_markdown` writes it. For
    /// a file: the transcript.
    Md,
    Srt,
    Vtt,
    /// The text of the txt export in a Word document. Binary: only
    /// `export_project` writes it, `export_project_text` refuses it.
    Docx,
    /// Segments with their times, and their words when `with_words`.
    Json,
    Csv,
    Html,
    /// One line per segment from `ExportOptions::template`, written as
    /// `.txt`.
    Perso,
}

/// Layout of an export. `klythi_core::export::ExportOptions` plus what the
/// screen decides. The defaults give the plain exports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct ExportOptions {
    /// Documents (txt, md, html, docx): one line per segment, with its start.
    pub timestamps: bool,
    /// With `timestamps`: start and end.
    pub end_time: bool,
    /// With `timestamps`: milliseconds.
    pub milliseconds: bool,
    /// Subtitles (srt, vtt): cut at this many characters per line, 0 for no
    /// cut, at most 200.
    pub chars_per_line: u32,
    /// With a cut: several lines per subtitle; off: one subtitle per line.
    pub multiple_lines: bool,
    /// Line of `Perso`, with `klythi_core::export::TEMPLATE_FIELDS` between
    /// braces; at most `klythi_core::export::MAX_TEMPLATE_LENGTH` characters.
    pub template: String,
    /// Only the favorite segments (the editor's "Favoris seuls" view).
    pub favorites_only: bool,
    /// Json only: each segment carries its words ("Segments et mots
    /// horodatés"). Refused (`InvalidInput`) unless
    /// `ProjectDetail::words_exportable`.
    pub with_words: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            timestamps: false,
            end_time: false,
            milliseconds: false,
            chars_per_line: 0,
            multiple_lines: true,
            template: klythi_core::export::DEFAULT_TEMPLATE.to_string(),
            favorites_only: false,
            with_words: false,
        }
    }
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

/// The project of `id`, copied out of the library so its lock is not held
/// while rendering or writing.
fn project_of(meetings: &MeetingManager, id: &str) -> ApiResult<Project> {
    let uuid = Uuid::parse_str(id).map_err(|_| invalid(format!("Not a project id: {id}")))?;
    meetings.library().get(uuid).cloned().ok_or_else(|| {
        ApiError::new(
            ApiErrorCode::NotFound,
            format!("No project {id} in the library"),
        )
    })
}

fn core_format(format: ExportFormat) -> Option<core::Format> {
    Some(match format {
        ExportFormat::Txt => core::Format::Txt,
        ExportFormat::Md => core::Format::Md,
        ExportFormat::Srt => core::Format::Srt,
        ExportFormat::Vtt => core::Format::Vtt,
        ExportFormat::Json => core::Format::Json,
        ExportFormat::Csv => core::Format::Csv,
        ExportFormat::Html => core::Format::Html,
        ExportFormat::Perso => core::Format::Custom,
        ExportFormat::Docx => return None,
    })
}

pub(crate) fn extension(format: ExportFormat) -> &'static str {
    core_format(format).map_or("docx", core::Format::extension)
}

/// The layout options, checked at the boundary: the core would silently
/// bring a wrong value back within bounds, the screen is told instead.
fn core_options(options: &ExportOptions) -> ApiResult<core::ExportOptions> {
    if options.chars_per_line as usize > core::MAX_CHARS_PER_LINE {
        return Err(invalid(format!(
            "chars_per_line is at most {}",
            core::MAX_CHARS_PER_LINE
        )));
    }
    if options.template.chars().count() > core::MAX_TEMPLATE_LENGTH {
        return Err(invalid(format!(
            "The template is at most {} characters",
            core::MAX_TEMPLATE_LENGTH
        )));
    }
    Ok(core::ExportOptions {
        timestamps: options.timestamps,
        end_time: options.end_time,
        milliseconds: options.milliseconds,
        chars_per_line: options.chars_per_line as usize,
        multiple_lines: options.multiple_lines,
        template: options.template.clone(),
    })
}

/// The project with only what the export keeps (favorites when asked).
fn selected(project: &Project, options: &ExportOptions) -> Project {
    let mut kept = project.clone();
    if options.favorites_only {
        kept.segments.retain(|s| s.favorite);
        kept.detailed.retain(|d| d.segment.favorite);
    }
    kept
}

/// Same rule as the editor's `words_exportable`: the segments still are the
/// ones first transcribed.
fn words_available(project: &Project) -> bool {
    project.detailed.len() == project.segments.len()
        && project
            .detailed
            .iter()
            .zip(&project.segments)
            .all(|(d, s)| d.segment == *s)
}

/// The project as text, in any format but docx.
fn render_text(
    project: &Project,
    format: ExportFormat,
    options: &ExportOptions,
) -> ApiResult<String> {
    let Some(core_format) = core_format(format) else {
        return Err(invalid("docx is binary: only export_project writes it"));
    };
    let layout = core_options(options)?;
    if format == ExportFormat::Perso && options.template.is_empty() {
        return Err(invalid("The template of the custom format is empty"));
    }
    let kept = selected(project, options);
    if format == ExportFormat::Json && options.with_words {
        if !words_available(project) {
            return Err(invalid(
                "The words are only exported for a text that was not edited",
            ));
        }
        let detailed: Vec<DetailedSegment> = kept
            .detailed
            .iter()
            .map(|d| DetailedSegment {
                segment: core::with_speakers(std::slice::from_ref(&d.segment)).remove(0),
                words: d.words.clone(),
            })
            .collect();
        return Ok(core::json(&detailed));
    }
    let segments = core::with_speakers(&kept.segments);
    // A meeting's Markdown is the whole report; a file's is the transcript.
    if let (ExportFormat::Md, Some(info)) = (format, &project.meeting) {
        let mut report = kept.clone();
        report.segments = segments;
        return Ok(core::meeting_markdown(
            &report,
            &report.title,
            info,
            &chrono::Local,
        ));
    }
    Ok(core::text(&segments, core_format, &layout))
}

/// The bytes of the export, docx included.
pub(crate) fn render_bytes(
    project: &Project,
    format: ExportFormat,
    options: &ExportOptions,
) -> ApiResult<Vec<u8>> {
    if format != ExportFormat::Docx {
        return render_text(project, format, options).map(String::into_bytes);
    }
    core_options(options)?;
    core::docx(&selected(project, options), &project.title, &chrono::Local).map_err(|e| {
        log::error!("docx export of {} failed: {e}", project.id);
        ApiError::new(ApiErrorCode::Internal, e.to_string())
    })
}

/// Writes `bytes` to `path` through a temporary file next to it, then renames
/// it over the target: a failure never leaves a half-written file under the
/// final name. An existing file is replaced.
/// `InvalidInput` unless `path` names a file to write: absolute, not a folder.
fn check_target(path: &Path) -> ApiResult<()> {
    if !path.is_absolute() {
        return Err(invalid(format!("Not an absolute path: {}", path.display())));
    }
    if path.is_dir() {
        return Err(invalid(format!("{} is a folder", path.display())));
    }
    if path.file_name().is_none() {
        return Err(invalid(format!("No file name in {}", path.display())));
    }
    Ok(())
}

/// Never replaces: a taken name gets "name-2.ext", "name-3.ext"... (the Mac's
/// `LotFichiers.ecrire`). Returns the file written.
fn write_unique(path: &Path, bytes: &[u8]) -> ApiResult<PathBuf> {
    check_target(path)?;
    klythi_core::export::write_new(path, bytes).map_err(|e| {
        // Never the path in the log, nor the error that quotes it: the
        // file's name is a title.
        log::error!("export failed: the file could not be written");
        ApiError::new(
            ApiErrorCode::Io,
            format!("Failed to write {}: {e}", path.display()),
        )
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> ApiResult<()> {
    check_target(path)?;
    let (Some(name), Some(parent)) = (path.file_name(), path.parent()) else {
        return Err(invalid(format!("No file name in {}", path.display())));
    };
    let io = |what: &str, e: std::io::Error| {
        log::error!("export failed: {what}: {:?}", e.kind());
        ApiError::new(
            ApiErrorCode::Io,
            format!("Failed to {what} {}: {e}", path.display()),
        )
    };
    let mut partial = std::ffi::OsString::from(".");
    partial.push(name);
    partial.push(format!(".{}.partial", Uuid::new_v4().simple()));
    let partial = parent.join(partial);
    let written = std::fs::write(&partial, bytes).map_err(|e| io("write", e));
    let renamed =
        written.and_then(|()| std::fs::rename(&partial, path).map_err(|e| io("write", e)));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    renamed
}

/// The save dialog's default name. A meeting: its date then its title, as the
/// Mac's `Reunions.nomFichier`; a file: the media's name without its
/// extension, as `VueFichiers.exporter`, and `-mots` with words. `-perso`
/// for the custom format.
fn suggested_name(project: &Project, format: ExportFormat, with_words: bool) -> String {
    let stem = match &project.meeting {
        Some(info) => {
            let name = core::markdown_file_name(&project.title, info.start, &chrono::Local);
            name.strip_suffix(".md").unwrap_or(&name).to_string()
        }
        None => {
            // Not `Path::file_stem`: the name is not a path of this system.
            let name = match project.name.rfind('.') {
                Some(dot) if dot > 0 => &project.name[..dot],
                _ => project.name.as_str(),
            };
            let clean = core::safe_file_name(name);
            let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
            let clean = if clean.is_empty() {
                "Transcription"
            } else {
                clean
            };
            format!("{clean}{}", if with_words { "-mots" } else { "" })
        }
    };
    // The custom format writes a .txt too: without its own name it would
    // offer to overwrite the plain text export of the same project.
    let own = if format == ExportFormat::Perso {
        "-perso"
    } else {
        ""
    };
    format!("{stem}{own}.{}", extension(format))
}

/// The project as text in `format`, for the clipboard or a preview.
/// `NotFound`; `InvalidInput` for `Docx`, or for `with_words` on an edited
/// text.
#[tauri::command]
#[specta::specta]
pub fn export_project_text(
    meetings: State<'_, Arc<MeetingManager>>,
    id: String,
    format: ExportFormat,
    options: ExportOptions,
) -> ApiResult<String> {
    render_text(&project_of(&meetings, &id)?, format, &options)
}

/// Writes the project to `path`, which the user picked in a save dialog, and
/// returns the path written. Also what `FileSettings::auto_export` runs. An existing file is replaced: the dialog asked.
/// `NotFound`; `InvalidInput` as above (and for a relative path or a folder);
/// `Io`.
#[tauri::command]
#[specta::specta]
pub fn export_project(
    meetings: State<'_, Arc<MeetingManager>>,
    id: String,
    format: ExportFormat,
    path: String,
    options: ExportOptions,
) -> ApiResult<String> {
    let project = project_of(&meetings, &id)?;
    write_export(&project, format, &path, &options, true)?;
    Ok(path)
}

/// Like `export_project`, for "write next to the media" (the Mac's
/// `LotFichiers.ecrire(remplacer: false)`): a file already at `path` is never
/// replaced, the text goes to "name-2.ext" and so on. Returns the path really
/// written. Same errors as `export_project`; `Io` when no free name is left
/// up to "-999".
#[tauri::command]
#[specta::specta]
pub fn export_project_beside(
    meetings: State<'_, Arc<MeetingManager>>,
    id: String,
    format: ExportFormat,
    path: String,
    options: ExportOptions,
) -> ApiResult<String> {
    let project = project_of(&meetings, &id)?;
    let written = write_export(&project, format, &path, &options, false)?;
    Ok(written.to_string_lossy().into_owned())
}

/// What the export commands do. `replace`: an existing file is replaced (the
/// save dialog asked); otherwise it is never touched, see `write_unique`.
/// Returns the file written.
pub(crate) fn write_export(
    project: &Project,
    format: ExportFormat,
    path: &str,
    options: &ExportOptions,
    replace: bool,
) -> ApiResult<PathBuf> {
    let bytes = render_bytes(project, format, options)?;
    let path = Path::new(path);
    if replace {
        write_atomic(path, &bytes)?;
        Ok(path.to_path_buf())
    } else {
        write_unique(path, &bytes)
    }
}

/// A file name for the project's export in `format`, with its extension:
/// "2026-11-27 Point produit.md" for a meeting; for a file, the media's name
/// without its extension, as on the Mac, plus `-mots` with words; through
/// `klythi_core::export::safe_file_name`. The save dialog's default.
/// `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn export_file_name(
    meetings: State<'_, Arc<MeetingManager>>,
    id: String,
    format: ExportFormat,
    with_words: bool,
) -> ApiResult<String> {
    Ok(suggested_name(
        &project_of(&meetings, &id)?,
        format,
        with_words,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_keep_the_raw_values_of_the_mac() {
        let raw = |format| serde_json::to_value(format).unwrap();
        assert_eq!(raw(ExportFormat::Txt), "txt");
        assert_eq!(raw(ExportFormat::Docx), "docx");
        assert_eq!(raw(ExportFormat::Md), "md");
    }

    #[test]
    fn missing_options_take_their_defaults() {
        let raw = |format| serde_json::to_value(format).unwrap();
        let options: ExportOptions = serde_json::from_str(r#"{"timestamps":true}"#).unwrap();
        assert!(options.timestamps && options.multiple_lines);
        assert_eq!(options.template, "[{debut}] {texte}");
        assert_eq!(raw(ExportFormat::Perso), "perso");
    }

    use chrono::{TimeZone, Utc};
    use klythi_core::{MeetingInfo, Segment, Word};

    fn file_project() -> Project {
        let now = Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let mut project = Project::new("Entretien: A/B.mp3", "fr", now);
        let mut second = Segment::new("Deuxième   phrase.", 2000, 3500);
        second.favorite = true;
        second.speaker = Some("Claire".into());
        project.segments = vec![Segment::new("Première phrase.", 0, 1800), second];
        project.detailed = project
            .segments
            .iter()
            .map(|s| DetailedSegment {
                segment: s.clone(),
                words: vec![Word {
                    text: "mot".into(),
                    start: s.start,
                    end: s.end,
                }],
            })
            .collect();
        project
    }

    fn meeting_project() -> Project {
        let mut project = file_project();
        project.title = "Point produit".into();
        project.meeting = Some(MeetingInfo::new(project.created));
        project
    }

    const ALL: [ExportFormat; 9] = [
        ExportFormat::Txt,
        ExportFormat::Md,
        ExportFormat::Srt,
        ExportFormat::Vtt,
        ExportFormat::Docx,
        ExportFormat::Json,
        ExportFormat::Csv,
        ExportFormat::Html,
        ExportFormat::Perso,
    ];

    #[test]
    fn every_format_is_written_non_empty_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let project = file_project();
        for format in ALL {
            let path = dir.path().join(format!("out.{}", extension(format)));
            write_export(
                &project,
                format,
                path.to_str().unwrap(),
                &ExportOptions::default(),
                true,
            )
            .unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(!bytes.is_empty(), "{format:?} is empty");
            if format == ExportFormat::Docx {
                assert_eq!(&bytes[..2], b"PK", "docx is a zip");
            } else {
                let text = String::from_utf8(bytes).unwrap();
                assert!(text.contains("Première phrase."), "{format:?}: {text}");
                assert!(text.contains("Claire : Deuxième phrase."), "{format:?}");
            }
        }
        assert!(std::fs::read_dir(dir.path()).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".partial")));
    }

    #[test]
    fn docx_is_refused_as_text_and_favorites_filter() {
        let project = file_project();
        let options = ExportOptions::default();
        let error = render_text(&project, ExportFormat::Docx, &options).unwrap_err();
        assert_eq!(error.code, ApiErrorCode::InvalidInput);
        let only = ExportOptions {
            favorites_only: true,
            ..options
        };
        let text = render_text(&project, ExportFormat::Txt, &only).unwrap();
        assert!(text.contains("Claire") && !text.contains("Première"));
    }

    #[test]
    fn words_need_the_original_segments() {
        let mut project = file_project();
        let with_words = ExportOptions {
            with_words: true,
            ..ExportOptions::default()
        };
        let json = render_text(&project, ExportFormat::Json, &with_words).unwrap();
        assert!(json.contains("\"mot\""), "{json}");
        project.segments[0].text = "Corrigée.".into();
        let error = render_text(&project, ExportFormat::Json, &with_words).unwrap_err();
        assert_eq!(error.code, ApiErrorCode::InvalidInput);
    }

    #[test]
    fn a_meeting_markdown_is_the_report_and_options_are_checked() {
        let project = meeting_project();
        let md = render_text(&project, ExportFormat::Md, &ExportOptions::default()).unwrap();
        assert!(md.starts_with("# Point produit"), "{md}");
        let long = ExportOptions {
            chars_per_line: 201,
            ..ExportOptions::default()
        };
        assert_eq!(
            render_text(&project, ExportFormat::Srt, &long)
                .unwrap_err()
                .code,
            ApiErrorCode::InvalidInput
        );
        let empty = ExportOptions {
            template: String::new(),
            ..ExportOptions::default()
        };
        assert!(render_text(&project, ExportFormat::Perso, &empty).is_err());
    }

    #[test]
    fn relative_paths_and_folders_are_refused_and_a_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let project = file_project();
        let options = ExportOptions::default();
        let refuse = |path: &str| {
            write_export(&project, ExportFormat::Txt, path, &options, true)
                .unwrap_err()
                .code
        };
        assert_eq!(refuse("relative/out.txt"), ApiErrorCode::InvalidInput);
        assert_eq!(
            refuse(dir.path().to_str().unwrap()),
            ApiErrorCode::InvalidInput
        );
        let missing = dir.path().join("absent").join("out.txt");
        assert_eq!(refuse(missing.to_str().unwrap()), ApiErrorCode::Io);
        let path = dir.path().join("out.txt");
        std::fs::write(&path, "old").unwrap();
        write_export(
            &project,
            ExportFormat::Txt,
            path.to_str().unwrap(),
            &options,
            true,
        )
        .unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Première"));
    }

    #[test]
    fn writing_beside_the_media_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let project = file_project();
        let options = ExportOptions::default();
        let path = dir.path().join("out.txt");
        std::fs::write(&path, "mine").unwrap();
        let write = |p: &Path| {
            write_export(
                &project,
                ExportFormat::Txt,
                p.to_str().unwrap(),
                &options,
                false,
            )
        };
        let second = write(&path).unwrap();
        assert_eq!(second, dir.path().join("out-2.txt"));
        assert_eq!(write(&path).unwrap(), dir.path().join("out-3.txt"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
        assert!(std::fs::read_to_string(second)
            .unwrap()
            .contains("Première"));
        assert_eq!(
            write(Path::new("relative.txt")).unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
    }

    #[test]
    fn file_names_follow_the_mac_and_lose_windows_characters() {
        let file = file_project();
        assert_eq!(
            suggested_name(&file, ExportFormat::Srt, false),
            "Entretien- A-B.srt"
        );
        assert_eq!(
            suggested_name(&file, ExportFormat::Json, true),
            "Entretien- A-B-mots.json"
        );
        let mut odd = file_project();
        odd.name = "...".into();
        assert_eq!(
            suggested_name(&odd, ExportFormat::Docx, false),
            "Transcription.docx"
        );
        let name = suggested_name(&meeting_project(), ExportFormat::Md, false);
        assert!(
            name.ends_with(" Point produit.md") && name.starts_with("2026-11-"),
            "{name}"
        );
    }
}
