// Filled by workstreams R (pastille, carnet), D (HUD) and the orchestrator (main, panneau).

//! The app's windows and their labels. Each small window is created hidden at
//! startup and shown by Rust (the HUD by the dictation, the pastille by the
//! recording and the detection, the panneau by a click on the tray icon); the
//! commands below are for the interface's own buttons. Every small window is
//! styled by `platform::style_window`: no taskbar button, never takes focus
//! (but the carnet, which takes typing), hidden from screen capture as on the
//! Mac (`sharingType = .none`).
//!
//! Already there and kept: `show_main_window_command`, to retire once the
//! screens use `open_main_window`.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::recording::PastilleAnchor;
use super::{not_implemented, ApiResult};

pub const MAIN_LABEL: &str = "main";
/// Handy's overlay, kept as the dictation HUD.
pub const HUD_LABEL: &str = "recording_overlay";
pub const PASTILLE_LABEL: &str = "pastille";
pub const CARNET_LABEL: &str = "carnet";
pub const PANNEAU_LABEL: &str = "panneau";

/// The carnet's size on first opening and its smallest size, in logical
/// pixels, as on the Mac. Its frame is then kept in
/// `MeetingSettings::carnet_frame`.
pub const CARNET_DEFAULT_SIZE: (u32, u32) = (380, 460);
pub const CARNET_MIN_SIZE: (u32, u32) = (300, 220);

/// A window of the app, serialized as its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum AppWindow {
    #[serde(rename = "main")]
    Main,
    #[serde(rename = "recording_overlay")]
    Hud,
    #[serde(rename = "pastille")]
    Pastille,
    #[serde(rename = "carnet")]
    Carnet,
    #[serde(rename = "panneau")]
    Panneau,
}

/// The screens of the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MainScreen {
    Dictations,
    Modes,
    Transcriptions,
    Meetings,
    Models,
    Settings,
}

/// Where the main window should go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MainRoute {
    pub screen: MainScreen,
    /// A project to open on that screen (the pastille's "Ouvrir").
    pub project_id: Option<String>,
}

/// Sent to the main window when another window or the tray asks it to show
/// a screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct NavigateTo {
    pub route: MainRoute,
}

/// A frame in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct WindowFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Shows the main window in front and, with a route, emits `NavigateTo`.
/// Closes the panneau when it is open.
#[tauri::command]
#[specta::specta]
pub fn open_main_window(route: Option<MainRoute>) -> ApiResult<()> {
    Err(not_implemented("open_main_window"))
}

/// Shows a small window. `Carnet`: only while recording (`InvalidInput`
/// otherwise), and emits `PastilleState` (`notebook_open`). `Hud` and
/// `Pastille` are driven by Rust: `InvalidInput`. `Main`: as
/// `open_main_window(None)`.
#[tauri::command]
#[specta::specta]
pub fn open_window(window: AppWindow) -> ApiResult<()> {
    Err(not_implemented("open_window"))
}

/// Hides a window (Esc in the carnet and the panneau). Hiding `Main` keeps
/// the app in the tray. Hiding the pastille while recording is
/// `InvalidInput`.
#[tauri::command]
#[specta::specta]
pub fn close_window(window: AppWindow) -> ApiResult<()> {
    Err(not_implemented("close_window"))
}

/// The pastille was dropped after a drag: it snaps to the nearest anchor
/// (thirds across, halves down, as on the Mac), which is saved in
/// `MeetingSettings::pastille_anchor` and returned. Emits
/// `MurmurSettingsChanged`.
#[tauri::command]
#[specta::specta]
pub fn pastille_drag_ended() -> ApiResult<PastilleAnchor> {
    Err(not_implemented("pastille_drag_ended"))
}

/// Quits the app (the panneau's "Quitter"), as the tray menu does: a meeting
/// being recorded is stopped and kept for its recovery note first.
#[tauri::command]
#[specta::specta]
pub fn quit_app() -> ApiResult<()> {
    Err(not_implemented("quit_app"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_reaches_the_interface_as_its_label() {
        assert_eq!(serde_json::to_value(AppWindow::Hud).unwrap(), HUD_LABEL);
        assert_eq!(
            serde_json::to_value(AppWindow::Carnet).unwrap(),
            CARNET_LABEL
        );
    }
}
