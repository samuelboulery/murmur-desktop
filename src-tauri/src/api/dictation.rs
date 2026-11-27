// Filled by workstream D (dictation, modes, history, HUD).

//! The dictation window (HUD, window `recording_overlay`) and the state of
//! the dictation as the other windows show it.
//!
//! Already there and kept (Handy): `commands::cancel_operation` cancels the
//! dictation under way; `shortcut::change_binding` and
//! `shortcut::change_shortcut_activation_setting` set the key and
//! hold-or-toggle; `shortcut::update_text_replacements` and
//! `shortcut::update_custom_words` hold the replacements and the vocabulary;
//! `shortcut::change_overlay_position_setting` and
//! `shortcut::change_overlay_style_setting` place and shape the HUD.
//!
//! To retire once `HudState` and `HudLevel` are emitted: the untyped overlay
//! events `show-overlay`, `hide-overlay`, `mic-level`, `recording-ready` and
//! `overlay-notice` of `overlay.rs`.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

/// Bars of the HUD's level meter. The HUD keeps the last `HUD_BARS` values of
/// `HudLevel`, the latest on the right.
pub const HUD_BARS: usize = 22;
/// How long an error stays on the HUD before it hides.
pub const HUD_ERROR_SECS: u64 = 3;
/// How long the HUD lists the modes after `next_mode` during a dictation.
pub const MODE_LIST_SECS: u64 = 2;
/// At most this many replacements (`shortcut::update_text_replacements`).
/// As on the Mac, a replacement matches whole words, ignoring case and
/// accents; an empty `to` deletes the match.
pub const MAX_REPLACEMENTS: usize = 200;

/// What the HUD shows. The Mac's `FenetreEtat`. The HUD takes no click:
/// Esc cancels through the shortcut (`commands::cancel_operation`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HudPhase {
    /// Nothing on screen.
    Hidden,
    /// The microphone is open. `locked`: the key was tapped, recording stays
    /// on until the next press (Handy's toggle; the Mac draws both alike).
    Listening { locked: bool },
    /// The key is up, the speech model finishes.
    Transcribing,
    /// The mode's text model reworks the text (spinner, "<mode>...").
    Formatting,
    /// A message already worded for the user, shown `HUD_ERROR_SECS`. As on
    /// the Mac, the HUD splits it at the first ". " into a title and a
    /// detail line.
    Error { message: String },
}

/// Everything the HUD draws but the level. Emitted on every change, to every
/// window: the tray panel and the Dictations screen follow it too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct HudState {
    pub phase: HudPhase,
    /// Name of the mode of this dictation; `None` when hidden or when the
    /// mode is `ModeProcessing::Raw` (the Mac shows no chip then, and no
    /// tint ever).
    pub mode_name: Option<String>,
    /// The text recognized so far, when the model streams; the HUD shows its
    /// last two lines. `None` otherwise.
    pub preview: Option<String>,
    /// `next_mode` was pressed during this dictation: list the modes
    /// (`list_modes`) with this one marked, for `MODE_LIST_SECS`.
    pub mode_list: bool,
    /// When listening began, Unix milliseconds: the HUD's timer counts from
    /// there. `None` when not listening.
    pub listening_since_ms: Option<i64>,
    /// Length of the captured sound once listening ended, in milliseconds
    /// ("0:12 de son"); the timer stops there.
    pub audio_ms: Option<i64>,
}

/// Microphone level while listening, at most 30 times a second, sent to the
/// `recording_overlay` window only. The gauge shifts one bar per event.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type, Event)]
pub struct HudLevel {
    /// 0 to 1.
    pub level: f32,
}

/// The HUD's state right now, for a window that opens after the last
/// `HudState` event.
#[tauri::command]
#[specta::specta]
pub fn get_hud_state() -> ApiResult<HudState> {
    Err(not_implemented("get_hud_state"))
}
