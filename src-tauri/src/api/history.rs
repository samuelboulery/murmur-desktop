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
//! app or mode), `toggle_history_entry_saved` (klythi has no saved flag), the
//! `HistoryUpdatePayload` event, and `transcribe_file`, which adds a file to
//! the history: files go to the library through `api::files`.

use std::sync::Arc;

use log::error;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::modes::{ModeList, ModeProcessing};
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::managers::history::HistoryManager;

/// Entries per page when the query gives no limit.
pub const DEFAULT_PAGE: u32 = 50;
/// Most entries in one page.
pub const MAX_PAGE: u32 = 200;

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
pub fn list_dictations(app: AppHandle, query: DictationQuery) -> ApiResult<DictationPage> {
    let hm = manager(&app);
    if let Err(e) = hm.apply_retention() {
        error!("History retention failed: {e:#}");
    }
    let conn = connect(&hm)?;
    let all = HistoryManager::dictations(&conn, query.trashed).map_err(db)?;
    let mut page = page(all, &query);
    page.entries = page.entries.into_iter().map(|d| hm.with_audio(d)).collect();
    Ok(page)
}

/// One dictation. `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn get_dictation(app: AppHandle, id: i64) -> ApiResult<Dictation> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    find(&conn, id).map(|d| hm.with_audio(d))
}

/// Moves dictations to the trash (sets `deleted_at`). Unknown ids are
/// skipped. Emits `DictationHistoryChanged::Updated` for each, or `Reset`.
#[tauri::command]
#[specta::specta]
pub fn trash_dictations(app: AppHandle, ids: Vec<i64>) -> ApiResult<()> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    let changed = HistoryManager::set_trashed(&conn, &ids, Some(now())).map_err(db)?;
    announce_each(&hm, &conn, &changed);
    Ok(())
}

/// Moves the whole history to the trash. Emits `Reset`.
#[tauri::command]
#[specta::specta]
pub fn trash_all_dictations(app: AppHandle) -> ApiResult<()> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    HistoryManager::trash_all(&conn, now()).map_err(db)?;
    hm.announce(DictationHistoryChanged::Reset);
    Ok(())
}

/// Takes a dictation out of the trash. `NotFound`. Emits `Updated`.
#[tauri::command]
#[specta::specta]
pub fn restore_dictation(app: AppHandle, id: i64) -> ApiResult<Dictation> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    find(&conn, id)?;
    HistoryManager::set_trashed(&conn, &[id], None).map_err(db)?;
    let entry = hm.with_audio(find(&conn, id)?);
    hm.announce(DictationHistoryChanged::Updated {
        entry: entry.clone(),
    });
    Ok(entry)
}

/// Deletes a trashed dictation for good, with its audio. `NotFound`;
/// `InvalidInput` when it is not in the trash. Emits `Purged`.
#[tauri::command]
#[specta::specta]
pub fn purge_dictation(app: AppHandle, id: i64) -> ApiResult<()> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    if find(&conn, id)?.deleted_at.is_none() {
        return Err(invalid(format!("dictation {id} is not in the trash")));
    }
    let files = HistoryManager::purge(&conn, id).map_err(db)?;
    hm.remove_audio(&files);
    hm.announce(DictationHistoryChanged::Purged { id });
    Ok(())
}

/// Deletes everything in the trash for good. Emits `Reset`.
#[tauri::command]
#[specta::specta]
pub fn empty_dictation_trash(app: AppHandle) -> ApiResult<()> {
    let hm = manager(&app);
    let conn = connect(&hm)?;
    let files = HistoryManager::empty_trash(&conn).map_err(db)?;
    hm.remove_audio(&files);
    hm.announce(DictationHistoryChanged::Reset);
    Ok(())
}

/// Puts the dictation's text on the clipboard; `raw`: the text as
/// recognized ("Copier le texte brut"). `NotFound`; `InvalidInput` for `raw`
/// without a `raw_text`.
#[tauri::command]
#[specta::specta]
pub fn copy_dictation(app: AppHandle, id: i64, raw: bool) -> ApiResult<()> {
    let conn = connect(&manager(&app))?;
    let dictation = find(&conn, id)?;
    let text = if raw {
        dictation
            .raw_text
            .ok_or_else(|| invalid(format!("dictation {id} has no raw text")))?
    } else {
        dictation.text
    };
    crate::clipboard::write_text_to_clipboard(&app, &text)
        .map_err(|e| ApiError::new(ApiErrorCode::Internal, e))
}

/// Runs a mode again on a dictation ("Retraiter avec..."): on `raw_text`, or
/// `text` without one, without context. Returns the new text and keeps
/// nothing. `NotFound` (dictation or mode); `InvalidInput` for a `Raw` mode;
/// `NoTextModel`.
#[tauri::command]
#[specta::specta]
pub async fn reprocess_dictation(app: AppHandle, id: i64, mode_id: String) -> ApiResult<String> {
    tauri::async_runtime::spawn_blocking(move || reprocess(&app, id, &mode_id))
        .await
        .map_err(|e| ApiError::new(ApiErrorCode::Internal, format!("reprocess: {e}")))?
}

fn reprocess(app: &AppHandle, id: i64, mode_id: &str) -> ApiResult<String> {
    let conn = connect(&manager(app))?;
    let dictation = find(&conn, id)?;
    let settings = crate::settings::get_settings(app);
    let list = ModeList::of(&settings);
    let mode = list
        .modes
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(mode_id))
        .ok_or_else(|| {
            ApiError::new(
                ApiErrorCode::NotFound,
                format!("no mode has the id {mode_id}"),
            )
        })?;
    if mode.processing == ModeProcessing::Raw {
        return Err(invalid(format!(
            "the mode {} does not rework the text",
            mode.name
        )));
    }
    let text = dictation.raw_text.unwrap_or(dictation.text);
    let language = dictation.language.unwrap_or_else(|| "fr".to_string());
    let core = super::modes::to_core(mode);
    let limit = super::modes::text_limit(settings.klythi.text_model.source);
    match klythi_core::modes::prepare(&core, &text, &language, None, limit) {
        klythi_core::modes::Prepared::Done(applied) => Ok(applied.text),
        klythi_core::modes::Prepared::Ask(request) => {
            let answer = super::text_model::ask(app, &request.instructions, &request.text)?;
            let applied =
                klythi_core::modes::accept(&core, &text, klythi_core::modes::Answer::Text(&answer));
            match applied.alert {
                None => Ok(applied.text),
                Some(alert) => Err(ApiError::new(ApiErrorCode::Internal, alert)),
            }
        }
    }
}

/// Replaces a dictation's text ("Remplacer dans l'historique"); the text
/// before goes to `raw_text` when it has none. `NotFound`; `InvalidInput`
/// for an empty text. Emits `Updated`.
#[tauri::command]
#[specta::specta]
pub fn set_dictation_text(app: AppHandle, id: i64, text: String) -> ApiResult<Dictation> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid("the text is empty"));
    }
    let hm = manager(&app);
    let conn = connect(&hm)?;
    find(&conn, id)?;
    HistoryManager::set_text(&conn, id, text).map_err(db)?;
    let entry = hm.with_audio(find(&conn, id)?);
    hm.announce(DictationHistoryChanged::Updated {
        entry: entry.clone(),
    });
    Ok(entry)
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
    app: AppHandle,
    query: DictationQuery,
    format: DictationExportFormat,
    path: String,
) -> ApiResult<()> {
    if path.trim().is_empty() {
        return Err(invalid("no file to write"));
    }
    let conn = connect(&manager(&app))?;
    let all = HistoryManager::dictations(&conn, query.trashed).map_err(db)?;
    let entries: Vec<Dictation> = all.into_iter().filter(|d| matches(d, &query)).collect();
    let body = export(&entries, format)?;
    std::fs::write(&path, body).map_err(|e| {
        error!(
            "Export of {} dictations failed: {:?}",
            entries.len(),
            e.kind()
        );
        ApiError::new(ApiErrorCode::Io, format!("cannot write {path}: {e}"))
    })
}

fn export(entries: &[Dictation], format: DictationExportFormat) -> ApiResult<String> {
    match format {
        DictationExportFormat::Txt => Ok(entries
            .iter()
            .map(|d| d.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")),
        DictationExportFormat::Json => serde_json::to_string_pretty(entries)
            .map_err(|e| ApiError::new(ApiErrorCode::Internal, format!("json: {e}"))),
    }
}

fn manager(app: &AppHandle) -> Arc<HistoryManager> {
    Arc::clone(&app.state::<Arc<HistoryManager>>())
}

fn connect(hm: &HistoryManager) -> ApiResult<Connection> {
    hm.get_connection().map_err(|e| {
        error!("History database not opened: {e:#}");
        ApiError::new(ApiErrorCode::Io, format!("history database: {e}"))
    })
}

fn db(e: rusqlite::Error) -> ApiError {
    error!("History database error: {e}");
    ApiError::new(ApiErrorCode::Io, format!("history database: {e}"))
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

fn find(conn: &Connection, id: i64) -> ApiResult<Dictation> {
    HistoryManager::dictation_by_id(conn, id)
        .map_err(db)?
        .ok_or_else(|| {
            ApiError::new(
                ApiErrorCode::NotFound,
                format!("no dictation has the id {id}"),
            )
        })
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// `Updated` for a few entries, `Reset` for many.
fn announce_each(hm: &HistoryManager, conn: &Connection, ids: &[i64]) {
    if ids.len() > 20 {
        return hm.announce(DictationHistoryChanged::Reset);
    }
    for &id in ids {
        match HistoryManager::dictation_by_id(conn, id) {
            Ok(Some(entry)) => hm.announce(DictationHistoryChanged::Updated {
                entry: hm.with_audio(entry),
            }),
            Ok(None) => {}
            Err(e) => {
                error!("Dictation {id} not read back: {e}");
                return hm.announce(DictationHistoryChanged::Reset);
            }
        }
    }
}

/// Whether a dictation holds every word of the search in its text or its
/// app's name, without case or accents (`Historique.filtrees`,
/// `localizedStandardContains`).
fn matches(dictation: &Dictation, query: &DictationQuery) -> bool {
    let search = klythi_core::fold(query.search.as_deref().unwrap_or_default().trim());
    if search.is_empty() {
        return true;
    }
    let found = |field: Option<&str>| field.is_some_and(|f| klythi_core::fold(f).contains(&search));
    found(Some(&dictation.text)) || found(dictation.app_name.as_deref())
}

/// The page of `entries` (in order) that `query` asks for: filtered by the
/// search, after the entry `cursor`, at most `limit`.
// ponytail: the whole history is read and filtered in memory, as the Mac
// does; move the search to SQL (a folding function) if it grows past
// tens of thousands of entries.
fn page(entries: Vec<Dictation>, query: &DictationQuery) -> DictationPage {
    let found: Vec<Dictation> = entries.into_iter().filter(|d| matches(d, query)).collect();
    let limit = query.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE) as usize;
    let start = query
        .cursor
        .and_then(|cursor| found.iter().position(|d| d.id == cursor))
        .map_or(0, |i| i + 1);
    let total = found.len() as u32;
    let entries: Vec<Dictation> = found.into_iter().skip(start).take(limit).collect();
    let next_cursor = (start + entries.len() < total as usize)
        .then(|| entries.last().map(|d| d.id))
        .flatten();
    DictationPage {
        entries,
        next_cursor,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database at Handy's schema of before klythi, migrated.
    fn old_database() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE transcription_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                file_name TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                saved BOOLEAN NOT NULL DEFAULT 0,
                title TEXT NOT NULL,
                transcription_text TEXT NOT NULL,
                post_processed_text TEXT,
                post_process_prompt TEXT,
                post_process_requested BOOLEAN NOT NULL DEFAULT 0
            );
            PRAGMA user_version = 4;
            INSERT INTO transcription_history (file_name, timestamp, title, transcription_text)
            VALUES ('old.wav', 10, 'old', 'an old dictation');",
        )
        .unwrap();
        HistoryManager::migrate_for_tests(&mut conn);
        conn
    }

    fn add(conn: &Connection, timestamp: i64, text: &str, app: Option<&str>) -> i64 {
        conn.execute(
            "INSERT INTO transcription_history (file_name, timestamp, title, transcription_text, app_name)
             VALUES ('a.wav', ?1, 't', ?2, ?3)",
            rusqlite::params![timestamp, text, app],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn query(search: Option<&str>, cursor: Option<i64>, limit: Option<u32>) -> DictationQuery {
        DictationQuery {
            search: search.map(str::to_string),
            trashed: false,
            cursor,
            limit,
        }
    }

    #[test]
    fn an_old_database_gains_the_new_columns_and_keeps_its_entries() {
        let mut conn = old_database();
        HistoryManager::migrate_for_tests(&mut conn);
        let all = HistoryManager::dictations(&conn, false).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].text, "an old dictation");
        assert_eq!((all[0].deleted_at, all[0].audio_ms), (None, None));
    }

    #[test]
    fn pages_go_latest_first_and_follow_the_cursor() {
        let conn = old_database();
        for t in 20..25 {
            add(&conn, t, &format!("entry {t}"), None);
        }
        let all = HistoryManager::dictations(&conn, false).unwrap();
        let first = page(all.clone(), &query(None, None, Some(2)));
        assert_eq!(first.total, 6);
        assert_eq!(first.entries[0].text, "entry 24");
        let second = page(all.clone(), &query(None, first.next_cursor, Some(2)));
        assert_eq!(second.entries[0].text, "entry 22");
        let last = page(all, &query(None, Some(second.entries[1].id), Some(10)));
        assert_eq!(last.entries.len(), 2);
        assert_eq!(last.next_cursor, None);
    }

    #[test]
    fn search_ignores_case_and_accents_in_text_and_app() {
        let conn = old_database();
        add(&conn, 20, "Réunion d'équipe", None);
        add(&conn, 21, "rien", Some("Éditeur"));
        let all = HistoryManager::dictations(&conn, false).unwrap();
        assert_eq!(
            page(all.clone(), &query(Some(" REUNION "), None, None)).total,
            1
        );
        assert_eq!(
            page(all.clone(), &query(Some("editeur"), None, None)).total,
            1
        );
        assert_eq!(page(all, &query(Some("absent"), None, None)).total, 0);
    }

    #[test]
    fn the_trash_holds_its_entries_until_restored_or_purged() {
        let conn = old_database();
        let a = add(&conn, 20, "first", None);
        let b = add(&conn, 21, "second", None);
        assert_eq!(
            HistoryManager::set_trashed(&conn, &[a, 999], Some(100)).unwrap(),
            vec![a]
        );
        // Trashing it again changes nothing.
        assert!(HistoryManager::set_trashed(&conn, &[a], Some(200))
            .unwrap()
            .is_empty());
        assert_eq!(HistoryManager::dictations(&conn, false).unwrap().len(), 2);
        let trash = HistoryManager::dictations(&conn, true).unwrap();
        assert_eq!((trash.len(), trash[0].deleted_at), (1, Some(100)));

        assert_eq!(
            HistoryManager::set_trashed(&conn, &[a], None).unwrap(),
            vec![a]
        );
        assert!(HistoryManager::dictations(&conn, true).unwrap().is_empty());

        HistoryManager::set_trashed(&conn, &[a, b], Some(300)).unwrap();
        assert_eq!(
            HistoryManager::purge(&conn, a).unwrap(),
            vec!["a.wav".to_string()]
        );
        assert_eq!(HistoryManager::empty_trash(&conn).unwrap().len(), 1);
        assert!(HistoryManager::dictation_by_id(&conn, b).unwrap().is_none());
    }

    #[test]
    fn retention_trashes_old_entries_then_purges_an_old_trash() {
        let conn = old_database();
        let day = 86_400;
        let now = 100 * day;
        let old = add(&conn, now - 10 * day, "old", None);
        let recent = add(&conn, now - day, "recent", None);
        // 0 days: nothing goes to the trash by age.
        let (trashed, _) = HistoryManager::retention(&conn, now, 0, 30).unwrap();
        assert_eq!(trashed, 0);
        let (trashed, purged) = HistoryManager::retention(&conn, now, 5, 30).unwrap();
        // The old entry of the old schema (timestamp 10) goes too.
        assert_eq!((trashed, purged.len()), (2, 0));
        assert!(HistoryManager::dictation_by_id(&conn, old)
            .unwrap()
            .unwrap()
            .deleted_at
            .is_some());
        assert!(HistoryManager::dictation_by_id(&conn, recent)
            .unwrap()
            .unwrap()
            .deleted_at
            .is_none());
        let (_, purged) = HistoryManager::retention(&conn, now + 31 * day, 0, 30).unwrap();
        assert_eq!(purged.len(), 2);
    }

    #[test]
    fn a_new_text_keeps_the_one_before_as_raw() {
        let conn = old_database();
        let id = add(&conn, 20, "dictated", None);
        HistoryManager::set_text(&conn, id, "reworked").unwrap();
        HistoryManager::set_text(&conn, id, "again").unwrap();
        let d = HistoryManager::dictation_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(d.text, "again");
        assert_eq!(d.raw_text.as_deref(), Some("dictated"));
    }

    #[test]
    fn exports_join_texts_or_write_json() {
        let conn = old_database();
        add(&conn, 20, "two", None);
        let all = HistoryManager::dictations(&conn, false).unwrap();
        assert_eq!(
            export(&all, DictationExportFormat::Txt).unwrap(),
            "two\n\nan old dictation"
        );
        let json: serde_json::Value =
            serde_json::from_str(&export(&all, DictationExportFormat::Json).unwrap()).unwrap();
        assert_eq!(json[0]["text"], "two");
    }
}
