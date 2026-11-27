// Filled by workstream G.

//! murmur's own settings, read and written whole. Handy's settings keep
//! their `change_*_setting` commands and `get_app_settings`, whose
//! `AppSettings::murmur` carries the same structure.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use std::sync::{Mutex, PoisonError};

use log::warn;
use murmur_core::text_models::CATALOG;
use tauri::AppHandle;

use super::modes::{ModeList, ModesChanged};
use super::voices::SUMMARY_INSTRUCTIONS_CHARS;
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::murmur_settings::MurmurSettings;
use crate::settings::{get_settings, write_settings};

/// Days of history before the trash: 0 (never) to 3650
/// (`VueReglages.bornesHistorique`).
const HISTORY_DAYS: std::ops::RangeInclusive<u32> = 0..=3650;
/// Days in the trash (`VueReglages.bornesCorbeille`).
const TRASH_DAYS: std::ops::RangeInclusive<u32> = 1..=365;

/// The settings changed: by `set_murmur_settings`, or by a command that
/// writes one of them (modes, a detection rule, the pastille's anchor).
/// Every window that shows a setting follows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type, Event)]
pub struct MurmurSettingsChanged {
    pub settings: MurmurSettings,
}

#[tauri::command]
#[specta::specta]
pub fn get_murmur_settings(app: AppHandle) -> ApiResult<MurmurSettings> {
    Ok(get_settings(&app).murmur)
}

/// Checks, saves and returns the settings as kept. `InvalidInput` names the
/// first field refused (an empty mode list, an active mode that is not in
/// it, a mode as `create_mode` refuses it, days out of range, instructions
/// too long, a `local_model` path that is not a GGUF, an Ollama address that
/// is not a URL, a shortcut already taken); nothing is saved then. Emits
/// `MurmurSettingsChanged`, and `ModesChanged` when the modes changed.
#[tauri::command]
#[specta::specta]
pub fn set_murmur_settings(app: AppHandle, settings: MurmurSettings) -> ApiResult<MurmurSettings> {
    // ponytail: one lock for the read-modify-write; other writers of the
    // store are not under it.
    static WRITE: Mutex<()> = Mutex::new(());
    let _guard = WRITE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut stored = get_settings(&app);
    let bindings: Vec<String> = stored
        .bindings
        .values()
        .map(|b| b.current_binding.clone())
        .collect();
    let settings = normalized(settings);
    validate(&settings, &bindings)?;
    let modes_changed = stored.murmur.modes != settings.modes
        || stored.murmur.active_mode_id != settings.active_mode_id;
    stored.murmur = settings.clone();
    write_settings(&app, stored);
    if let Err(e) = (MurmurSettingsChanged {
        settings: settings.clone(),
    })
    .emit(&app)
    {
        warn!("Failed to emit MurmurSettingsChanged: {e}");
    }
    if modes_changed {
        let list = ModeList::of(&get_settings(&app));
        if let Err(e) = (ModesChanged {
            modes: list.modes,
            active_id: list.active,
        })
        .emit(&app)
        {
            warn!("Failed to emit ModesChanged: {e}");
        }
    }
    crate::shortcut::sync_next_mode_shortcut(&app);
    Ok(settings)
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

/// Blank shortcuts count as none; the Ollama address and the model are trimmed.
fn normalized(mut s: MurmurSettings) -> MurmurSettings {
    let clean = |o: Option<String>| o.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    s.dictation.next_mode_shortcut = clean(s.dictation.next_mode_shortcut.take());
    s.meeting.marker_shortcut = clean(s.meeting.marker_shortcut.take());
    s.meeting.notebook_shortcut = clean(s.meeting.notebook_shortcut.take());
    s.text_model.local_model = s.text_model.local_model.trim().to_string();
    s.text_model.ollama_url = s.text_model.ollama_url.trim().to_string();
    s
}

/// A shortcut compared without case, spaces or modifier order.
fn shortcut_key(shortcut: &str) -> String {
    let mut parts: Vec<String> = shortcut
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    parts.sort();
    parts.join("+")
}

/// The first reason `settings` cannot be saved (`Reglages.valider`).
/// `bindings` are Handy's own shortcuts, which nothing of murmur may take.
fn validate(s: &MurmurSettings, bindings: &[String]) -> ApiResult<()> {
    let own = [
        (
            "dictation.next_mode_shortcut",
            &s.dictation.next_mode_shortcut,
        ),
        ("meeting.marker_shortcut", &s.meeting.marker_shortcut),
        ("meeting.notebook_shortcut", &s.meeting.notebook_shortcut),
    ];
    let mut taken: Vec<String> = bindings
        .iter()
        .filter(|b| !b.trim().is_empty())
        .map(|b| shortcut_key(b))
        .collect();
    let mut own_keys = Vec::new();
    for (field, shortcut) in own {
        let Some(shortcut) = shortcut else { continue };
        let key = shortcut_key(shortcut);
        if taken.contains(&key) {
            return Err(invalid(format!("{field}: {shortcut} is already taken")));
        }
        taken.push(key.clone());
        own_keys.push(key);
    }
    // Modes: the list, the active id, each mode's shortcut against the rest.
    let list = ModeList {
        modes: s.modes.clone(),
        active: s.active_mode_id.clone(),
    };
    let mut taken_by_modes: Vec<String> = bindings.to_vec();
    taken_by_modes.extend(
        [
            &s.dictation.next_mode_shortcut,
            &s.meeting.marker_shortcut,
            &s.meeting.notebook_shortcut,
        ]
        .into_iter()
        .flatten()
        .cloned(),
    );
    list.check(&taken_by_modes)
        .map_err(|e| invalid(format!("modes: {}", e.message)))?;
    if !HISTORY_DAYS.contains(&s.dictation.history_days) {
        return Err(invalid(format!(
            "dictation.history_days is {}, expected 0 to 3650",
            s.dictation.history_days
        )));
    }
    if !TRASH_DAYS.contains(&s.dictation.trash_days) {
        return Err(invalid(format!(
            "dictation.trash_days is {}, expected 1 to 365",
            s.dictation.trash_days
        )));
    }
    if s.meeting.summary_instructions.chars().count() > SUMMARY_INSTRUCTIONS_CHARS {
        return Err(invalid(format!(
            "meeting.summary_instructions is longer than {SUMMARY_INSTRUCTIONS_CHARS} characters"
        )));
    }
    if !is_local_model(&s.text_model.local_model) {
        return Err(invalid(
            "text_model.local_model is neither a model of the catalog nor the path of a .gguf file",
        ));
    }
    if !is_http_url(&s.text_model.ollama_url) {
        return Err(invalid("text_model.ollama_url is not an http or https URL"));
    }
    Ok(())
}

/// A catalog id, or an absolute path ending in `.gguf`.
fn is_local_model(value: &str) -> bool {
    if CATALOG.iter().any(|m| m.id == value) {
        return true;
    }
    let path = std::path::Path::new(value);
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
}

/// `http://` or `https://`, then a host, no whitespace.
fn is_http_url(value: &str) -> bool {
    let rest = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"));
    rest.is_some_and(|r| {
        !r.is_empty()
            && !r.starts_with(['/', ':', '?', '#'])
            && !value.chars().any(char::is_whitespace)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(s: &MurmurSettings, field: &str) {
        let e = validate(s, &["ctrl+space".to_string()]).unwrap_err();
        assert_eq!(e.code, ApiErrorCode::InvalidInput);
        assert!(e.message.contains(field), "{} lacks {field}", e.message);
    }

    #[test]
    fn the_defaults_are_accepted() {
        assert!(validate(&MurmurSettings::default(), &[]).is_ok());
    }

    #[test]
    fn modes_are_checked() {
        let mut s = MurmurSettings::default();
        s.modes.clear();
        refused(&s, "modes");
        let mut s = MurmurSettings::default();
        s.active_mode_id = Some("99999999-0000-4000-8000-000000000000".into());
        refused(&s, "modes");
        let mut s = MurmurSettings::default();
        s.modes[1].name = " ".into();
        refused(&s, "modes");
    }

    #[test]
    fn days_are_bounded() {
        let mut s = MurmurSettings::default();
        s.dictation.history_days = 3651;
        refused(&s, "history_days");
        let mut s = MurmurSettings::default();
        s.dictation.trash_days = 0;
        refused(&s, "trash_days");
        s.dictation.trash_days = 366;
        refused(&s, "trash_days");
    }

    #[test]
    fn instructions_are_capped() {
        let mut s = MurmurSettings::default();
        s.meeting.summary_instructions = "a".repeat(SUMMARY_INSTRUCTIONS_CHARS);
        assert!(validate(&s, &[]).is_ok());
        s.meeting.summary_instructions.push('a');
        refused(&s, "summary_instructions");
    }

    #[test]
    fn local_model_is_a_catalog_id_or_a_gguf_path() {
        let mut s = MurmurSettings::default();
        s.text_model.local_model = "/models/mine.GGUF".into();
        assert!(validate(&s, &[]).is_ok());
        for bad in ["", "unknown.gguf", "relative/mine.gguf", "/models/mine.bin"] {
            s.text_model.local_model = bad.into();
            refused(&s, "local_model");
        }
    }

    #[test]
    fn ollama_address_is_an_http_url() {
        let mut s = MurmurSettings::default();
        s.text_model.ollama_url = "https://box.local:11434".into();
        assert!(validate(&s, &[]).is_ok());
        for bad in ["", "box.local", "ftp://box", "http://", "http:// box"] {
            s.text_model.ollama_url = bad.into();
            refused(&s, "ollama_url");
        }
    }

    #[test]
    fn shortcuts_already_taken_are_refused() {
        let mut s = MurmurSettings::default();
        s.dictation.next_mode_shortcut = Some("Space+Ctrl".into());
        refused(&s, "next_mode_shortcut");
        s.dictation.next_mode_shortcut = Some("alt+m".into());
        s.meeting.marker_shortcut = Some("alt+m".into());
        refused(&s, "marker_shortcut");
        let mut s = MurmurSettings::default();
        s.modes[0].shortcut = Some("ctrl+space".into());
        refused(&s, "modes");
    }

    #[test]
    fn blank_shortcuts_become_none() {
        let mut s = MurmurSettings::default();
        s.dictation.next_mode_shortcut = Some("  ".into());
        assert_eq!(normalized(s).dictation.next_mode_shortcut, None);
    }
}
