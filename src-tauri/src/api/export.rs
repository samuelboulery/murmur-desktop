// Filled by workstream L (library, editor, files, exports).

//! Exports of a library project. `murmur_core::export` already writes txt,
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

use serde::{Deserialize, Serialize};
use specta::Type;

use super::{not_implemented, ApiResult};

/// The export formats of the menus, with the Mac's raw values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Txt,
    /// For a meeting: the whole report (title, date, summary, notes,
    /// transcript), as `murmur_core::export::meeting_markdown` writes it. For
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

/// Layout of an export. `murmur_core::export::ExportOptions` plus what the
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
    /// Line of `Perso`, with `murmur_core::export::TEMPLATE_FIELDS` between
    /// braces; at most `murmur_core::export::MAX_TEMPLATE_LENGTH` characters.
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
            template: murmur_core::export::DEFAULT_TEMPLATE.to_string(),
            favorites_only: false,
            with_words: false,
        }
    }
}

/// The project as text in `format`, for the clipboard or a preview.
/// `NotFound`; `InvalidInput` for `Docx`, or for `with_words` on an edited
/// text.
#[tauri::command]
#[specta::specta]
pub fn export_project_text(
    id: String,
    format: ExportFormat,
    options: ExportOptions,
) -> ApiResult<String> {
    Err(not_implemented("export_project_text"))
}

/// Writes the project to `path`, which the user picked in a save dialog, and
/// returns the path written. Also what `FileSettings::auto_export` runs. An existing file is replaced: the dialog asked.
/// `NotFound`; `InvalidInput` as above; `Io`.
#[tauri::command]
#[specta::specta]
pub fn export_project(
    id: String,
    format: ExportFormat,
    path: String,
    options: ExportOptions,
) -> ApiResult<String> {
    Err(not_implemented("export_project"))
}

/// A file name for the project's export in `format`, with its extension:
/// "2026-11-27 Point produit.md" for a meeting; for a file, the media's name
/// without its extension, as on the Mac, plus `-mots` with words; through
/// `murmur_core::export::safe_file_name`. The save dialog's default.
/// `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn export_file_name(id: String, format: ExportFormat, with_words: bool) -> ApiResult<String> {
    Err(not_implemented("export_file_name"))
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
}
