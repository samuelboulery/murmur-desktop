// Filled by workstream D (dictation, modes, history, HUD).

//! The history of dictations: Handy's SQLite table, with the app and the mode
//! of each dictation and a trash (`deleted_at`).
//!
//! Already there and kept (Handy): `commands::history::get_audio_file_path`,
//! `retry_history_entry_transcription`, `cancel_history_entry_transcription`
//! (with the `TranscriptionJob` event), `update_history_limit`,
//! `update_recording_retention_period`.
//!
//! Retention, as on the Mac: `update_history_limit` keeps the latest N
//! (default 200), `DictationSettings::history_days` moves older entries to the
//! trash (0: never), `DictationSettings::trash_days` purges the trash
//! (default 30). `DictationSettings::keep_history` off: nothing is written.
//! Search looks in the text and the app name.
//!
//! To retire once the Dictations screen uses this file:
//! `get_history_entries` and `delete_history_entry` (no search, no trash, no
//! app or mode), `toggle_history_entry_saved` (murmur has no saved flag), the
//! `HistoryUpdatePayload` event, and `transcribe_file`, which adds a file to
//! the history: files go to the library through `api::files`.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

/// Entries per page when the query gives no limit.
pub const DEFAULT_PAGE: u32 = 50;

/// One dictation that was pasted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Dictation {
    pub id: i64,
    /// The text that was pasted.
    pub text: String,
    /// The text as recognized, before the mode and the replacements; `None`
    /// when it is the same.
    pub raw_text: Option<String>,
    /// Unix seconds.
    pub timestamp: i64,
    /// The app in front at key press: displayed name and `AppRef::id`.
    pub app_name: Option<String>,
    pub app_id: Option<String>,
    /// Name of the mode at the time; it may have been renamed or deleted
    /// since.
    pub mode_name: Option<String>,
    pub language: Option<String>,
    /// Length of the sound, in milliseconds.
    pub audio_ms: Option<i64>,
    /// File name of the kept audio, for `get_audio_file_path`; `None` once
    /// the retention removed it.
    pub audio_file: Option<String>,
    /// Unix seconds of the move to the trash; `None` for a live entry.
    pub deleted_at: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, Type)]
pub struct DictationQuery {
    /// Words to find in the text or the app name, ignoring case and accents,
    /// trimmed. `None` or empty: everything.
    pub search: Option<String>,
    /// The trash instead of the history.
    pub trashed: bool,
    /// `DictationPage::next_cursor` of the page before; `None` for the first.
    pub cursor: Option<i64>,
    /// `None`: `DEFAULT_PAGE`. At most 200.
    pub limit: Option<u32>,
}

/// A page of dictations, the latest first (the latest deletion first in the
/// trash).
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct DictationPage {
    pub entries: Vec<Dictation>,
    /// `None` on the last page.
    pub next_cursor: Option<i64>,
    /// Entries matching the query in all.
    pub total: u32,
}

/// The history changed. A list patches itself, or reads again on `Reset`.
#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum DictationHistoryChanged {
    /// A dictation was just pasted.
    Added { entry: Dictation },
    /// Its text changed (transcribed again), or it moved to or from the trash
    /// (`deleted_at` tells).
    Updated { entry: Dictation },
    /// Gone for good.
    Purged { id: i64 },
    /// Many entries changed at once (trash emptied, retention): read again.
    Reset,
}

/// A page of the history or of its trash.
#[tauri::command]
#[specta::specta]
pub fn list_dictations(query: DictationQuery) -> ApiResult<DictationPage> {
    Err(not_implemented("list_dictations"))
}

/// One dictation. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn get_dictation(id: i64) -> ApiResult<Dictation> {
    Err(not_implemented("get_dictation"))
}

/// Moves dictations to the trash (sets `deleted_at`). Unknown ids are
/// skipped. Emits `DictationHistoryChanged::Updated` for each, or `Reset`.
#[tauri::command]
#[specta::specta]
pub fn trash_dictations(ids: Vec<i64>) -> ApiResult<()> {
    Err(not_implemented("trash_dictations"))
}

/// Moves the whole history to the trash. Emits `Reset`.
#[tauri::command]
#[specta::specta]
pub fn trash_all_dictations() -> ApiResult<()> {
    Err(not_implemented("trash_all_dictations"))
}

/// Takes a dictation out of the trash. `NotFound`. Emits `Updated`.
#[tauri::command]
#[specta::specta]
pub fn restore_dictation(id: i64) -> ApiResult<Dictation> {
    Err(not_implemented("restore_dictation"))
}

/// Deletes a trashed dictation for good, with its audio. `NotFound`;
/// `InvalidInput` when it is not in the trash. Emits `Purged`.
#[tauri::command]
#[specta::specta]
pub fn purge_dictation(id: i64) -> ApiResult<()> {
    Err(not_implemented("purge_dictation"))
}

/// Deletes everything in the trash for good. Emits `Reset`.
#[tauri::command]
#[specta::specta]
pub fn empty_dictation_trash() -> ApiResult<()> {
    Err(not_implemented("empty_dictation_trash"))
}

/// Puts the dictation's text on the clipboard; `raw`: the text as
/// recognized ("Copier le texte brut"). `NotFound`; `InvalidInput` for `raw`
/// without a `raw_text`.
#[tauri::command]
#[specta::specta]
pub fn copy_dictation(id: i64, raw: bool) -> ApiResult<()> {
    Err(not_implemented("copy_dictation"))
}

/// Runs a mode again on a dictation ("Retraiter avec..."): on `raw_text`, or
/// `text` without one, without context. Returns the new text and keeps
/// nothing. `NotFound` (dictation or mode); `InvalidInput` for a `Raw` mode;
/// `NoTextModel`.
#[tauri::command]
#[specta::specta]
pub fn reprocess_dictation(id: i64, mode_id: String) -> ApiResult<String> {
    Err(not_implemented("reprocess_dictation"))
}

/// Replaces a dictation's text ("Remplacer dans l'historique"); the text
/// before goes to `raw_text` when it has none. `NotFound`; `InvalidInput`
/// for an empty text. Emits `Updated`.
#[tauri::command]
#[specta::specta]
pub fn set_dictation_text(id: i64, text: String) -> ApiResult<Dictation> {
    Err(not_implemented("set_dictation_text"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum DictationExportFormat {
    /// The texts, a blank line between two.
    Txt,
    /// The `Dictation` entries.
    Json,
}

/// Writes every dictation matching `query` (all pages, `cursor` and `limit`
/// ignored) to `path`, picked in a save dialog. `Io`.
#[tauri::command]
#[specta::specta]
pub fn export_dictations(
    query: DictationQuery,
    format: DictationExportFormat,
    path: String,
) -> ApiResult<()> {
    Err(not_implemented("export_dictations"))
}
