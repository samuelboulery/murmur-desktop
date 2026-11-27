// Filled by the orchestrator (settings, lib.rs, murmur_settings.rs, Cargo.toml, capabilities).

//! murmur's own settings, read and written whole. Handy's settings keep
//! their `change_*_setting` commands and `get_app_settings`, whose
//! `AppSettings::murmur` carries the same structure.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};
use crate::murmur_settings::MurmurSettings;

/// The settings changed: by `set_murmur_settings`, or by a command that
/// writes one of them (modes, a detection rule, the pastille's anchor).
/// Every window that shows a setting follows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type, Event)]
pub struct MurmurSettingsChanged {
    pub settings: MurmurSettings,
}

#[tauri::command]
#[specta::specta]
pub fn get_murmur_settings() -> ApiResult<MurmurSettings> {
    Err(not_implemented("get_murmur_settings"))
}

/// Checks, saves and returns the settings as kept. `InvalidInput` names the
/// first field refused (an empty mode list, an active mode that is not in
/// it, a mode as `create_mode` refuses it, days out of range, instructions
/// too long, a `local_model` path that is not a GGUF, an Ollama address that
/// is not a URL, a shortcut already taken); nothing is saved then. Emits
/// `MurmurSettingsChanged`, and `ModesChanged` when the modes changed.
#[tauri::command]
#[specta::specta]
pub fn set_murmur_settings(settings: MurmurSettings) -> ApiResult<MurmurSettings> {
    Err(not_implemented("set_murmur_settings"))
}
