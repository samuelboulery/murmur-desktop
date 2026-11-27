// Filled by workstream D (dictation, modes, history, HUD).

//! Dictation modes: what the text model does with the recognized text, and
//! the apps that switch a mode on by themselves. Stored in
//! `MurmurSettings::modes` and `MurmurSettings::active_mode_id`; these
//! commands are the only way to change them.
//!
//! Resolution at key press, as on the Mac (`Modes.resoudre`): the mode whose
//! own shortcut was pressed, else the first mode whose `apps` holds the
//! foreground app, else the active mode, else the first of the list.
//!
//! Order of a dictation, as on the Mac (`Coordinateur.finaliser`): speech
//! model, filler words removed, replacements, then the mode's text model,
//! then the paste. The replacements run before the mode.
//!
//! The Mac stores SF Symbols and French tint names (`bleu`); murmur stores
//! the interface's own icon keys and English tint names (`blue`).

//! To retire once the Modes screen uses this file: Handy's post-processing
//! prompts, which modes replace (`shortcut::change_post_process_enabled_setting`,
//! `add_post_process_prompt`, `update_post_process_prompt`,
//! `delete_post_process_prompt`, `set_post_process_selected_prompt`). The
//! provider commands stay: they choose the `Remote` text model.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

/// At most this many modes.
pub const MAX_MODES: usize = 50;
/// Longest `Mode::instructions`, in characters.
pub const MAX_MODE_INSTRUCTIONS: usize = 2_000;
/// How long the text model may take before the raw text is pasted instead.
pub const MODE_BUDGET_SECS: u64 = 20;
/// Each piece of context (app, selection, clipboard) is cut to this many
/// characters. `ModeProcessing::Instruction` refuses a longer selection.
pub const CONTEXT_CHARS: usize = 2_000;

/// What the text model does with the recognized text, after the replacements
/// and before the paste. The Mac's `Traitement` (`brut`, `nettoyage`,
/// `message`, `courriel`, `note`, `personnalise`, `consigne`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModeProcessing {
    /// Pasted as recognized. The only one that needs no text model.
    #[default]
    Raw,
    /// Punctuation and capitals, hesitations removed, words kept.
    Cleanup,
    /// A message ready to send.
    Message,
    /// An email: greeting, body, closing.
    Email,
    /// A note: bullets, decisions and actions.
    Note,
    /// The user's own instructions (`Mode::instructions`), which may not be
    /// empty.
    Custom,
    /// The dictation is an instruction applied to the selected text, which it
    /// replaces. Without a selection: raw text. On a failure nothing is
    /// pasted and the selection stays.
    Instruction,
}

/// One dictation mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Mode {
    /// A UUID. The four shipped modes keep fixed ids (`default_modes`).
    pub id: String,
    pub name: String,
    /// Icon key, one of the interface's icon set (`mic`, `message`, `mail`,
    /// `note`, ...). Unknown keys show the default icon.
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Tint name of the design tokens (`gray`, `blue`, `indigo`, `orange`,
    /// ...).
    #[serde(default = "default_tint")]
    pub tint: String,
    #[serde(default)]
    pub processing: ModeProcessing,
    /// Read only by `ModeProcessing::Custom`.
    #[serde(default)]
    pub instructions: String,
    /// Apps that switch this mode on: `AppRef::id` values (the executable
    /// name on Windows, lowercase, such as `outlook.exe`; the bundle id on
    /// macOS).
    #[serde(default)]
    pub apps: Vec<String>,
    /// Gives the model the foreground app's name, the selected text and the
    /// clipboard, each cut to `CONTEXT_CHARS`. No effect on `Raw`.
    #[serde(default)]
    pub context: bool,
    /// Global shortcut that starts a dictation in this mode (first press) and
    /// pastes it (second press), in the format of Handy's bindings
    /// (`ctrl+alt+m`). `None`: no shortcut.
    #[serde(default)]
    pub shortcut: Option<String>,
}

fn default_icon() -> String {
    "mic".to_string()
}

fn default_tint() -> String {
    "blue".to_string()
}

/// The modes of a first launch, with the Mac's fixed ids: the active mode a
/// user saved stays valid after an update. The first one pastes exactly what
/// was recognized.
pub fn default_modes() -> Vec<Mode> {
    let mode = |n: u8, name: &str, icon: &str, tint: &str, processing| Mode {
        id: format!("0000000{n}-0000-4000-8000-000000000000"),
        name: name.to_string(),
        icon: icon.to_string(),
        tint: tint.to_string(),
        processing,
        instructions: String::new(),
        apps: Vec::new(),
        context: false,
        shortcut: None,
    };
    vec![
        mode(1, "Voix brute", "mic", "gray", ModeProcessing::Raw),
        mode(2, "Message", "message", "blue", ModeProcessing::Message),
        mode(3, "Courriel", "mail", "indigo", ModeProcessing::Email),
        mode(4, "Note", "note", "orange", ModeProcessing::Note),
    ]
}

/// A mode to create: everything but its id.
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct ModeDraft {
    pub name: String,
    pub icon: String,
    pub tint: String,
    pub processing: ModeProcessing,
    pub instructions: String,
    pub apps: Vec<String>,
    pub context: bool,
    pub shortcut: Option<String>,
}

/// The modes in their order, and the one chosen by hand.
#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub struct ModesChanged {
    pub modes: Vec<Mode>,
    /// `None`: the first of the list.
    pub active_id: Option<String>,
}

/// An app a mode can be tied to, or that a meeting is detected in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AppRef {
    /// Stable identifier: the executable name on Windows, lowercase
    /// (`teams.exe`); the bundle id on macOS.
    pub id: String,
    /// Displayed name ("Microsoft Teams").
    pub name: String,
}

/// The modes and the active one.
#[tauri::command]
#[specta::specta]
pub fn list_modes() -> ApiResult<ModesChanged> {
    Err(not_implemented("list_modes"))
}

/// Adds a mode at the end of the list. `InvalidInput`: empty name, more than
/// `MAX_MODES`, instructions empty for `Custom` or longer than
/// `MAX_MODE_INSTRUCTIONS`, a shortcut already taken. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn create_mode(draft: ModeDraft) -> ApiResult<Mode> {
    Err(not_implemented("create_mode"))
}

/// Replaces the mode of the same id. `NotFound`, or `InvalidInput` as for
/// `create_mode`. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn update_mode(mode: Mode) -> ApiResult<Mode> {
    Err(not_implemented("update_mode"))
}

/// Removes a mode. The last one cannot be removed (`InvalidInput`). When it
/// was the active one, the first of the list becomes active. Emits
/// `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn delete_mode(id: String) -> ApiResult<()> {
    Err(not_implemented("delete_mode"))
}

/// Puts the modes in the order of `ids`, which must hold every id once
/// (`InvalidInput` otherwise). Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn reorder_modes(ids: Vec<String>) -> ApiResult<()> {
    Err(not_implemented("reorder_modes"))
}

/// Chooses the mode used when no app claims one. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn set_active_mode(id: String) -> ApiResult<()> {
    Err(not_implemented("set_active_mode"))
}

/// Moves to the next mode of the list, wrapping around, and returns it. What
/// the `DictationSettings::next_mode_shortcut` does. Outside a dictation it
/// changes and saves the active mode (emits `ModesChanged`); during one it
/// changes only that dictation's mode and the HUD lists the modes
/// (`HudState::mode_list`).
#[tauri::command]
#[specta::specta]
pub fn next_mode() -> ApiResult<Mode> {
    Err(not_implemented("next_mode"))
}

/// The apps with a window right now, for the app picker of a mode and of the
/// meeting detection rules. `Unsupported` on macOS for now.
#[tauri::command]
#[specta::specta]
pub fn list_running_apps() -> ApiResult<Vec<AppRef>> {
    Err(not_implemented("list_running_apps"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_saved_without_its_newer_fields_still_reads() {
        let mode: Mode = serde_json::from_str(r#"{"id":"x","name":"Old"}"#).unwrap();
        assert_eq!(mode.processing, ModeProcessing::Raw);
        assert_eq!(mode.icon, "mic");
        assert!(mode.apps.is_empty() && mode.shortcut.is_none());
    }

    #[test]
    fn the_shipped_modes_keep_the_ids_of_the_mac() {
        let modes = default_modes();
        assert_eq!(modes.len(), 4);
        assert_eq!(modes[0].id, "00000001-0000-4000-8000-000000000000");
        assert_eq!(modes[0].processing, ModeProcessing::Raw);
    }
}
