// Filled by workstream R (recording, meeting detection, window styles).

//! What murmur asks of the operating system beyond Tauri: who holds the
//! microphone, which app is in front, which apps run, and how the small
//! windows look. Windows first (`windows.rs`); every other system gets the
//! stubs of `macos.rs`, which return `Unsupported` until the macOS build
//! needs them.
//!
//! These are seams for the Rust side, not commands: `api::modes` and
//! `api::recording` call them.

// Nothing calls these seams until their workstream does.
#![allow(dead_code)]

use crate::api::modes::AppRef;
use crate::api::ApiResult;

// The file is named after the system, so inside `windows.rs` the crate of
// the same name is reached as `::windows`.
#[cfg(not(windows))]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use macos as imp;
#[cfg(windows)]
use windows as imp;

/// A process that has the microphone open right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicUser {
    pub pid: u32,
    pub app: AppRef,
}

/// How a small window is dressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowStyle {
    /// The dictation HUD: click-through, never focused, on top.
    Hud,
    /// The meeting bar: on top, never focused, draggable.
    Pastille,
    /// The notebook: on top, takes the keyboard, resizable.
    Carnet,
    /// The tray panel: closes when it loses the focus.
    Panneau,
}

/// The processes holding the microphone (Windows: the capture sessions of
/// the default and the other capture endpoints, `IAudioSessionManager2`).
/// murmur itself is left out.
pub fn mic_users() -> ApiResult<Vec<MicUser>> {
    imp::mic_users()
}

/// The app of the foreground window, `None` when the desktop has the focus.
pub fn foreground_app() -> ApiResult<Option<AppRef>> {
    imp::foreground_app()
}

/// The apps with at least one visible window, by name, without duplicates.
pub fn running_apps() -> ApiResult<Vec<AppRef>> {
    imp::running_apps()
}

/// The executable name of a process, lowercase (`teams.exe`); `None` when it
/// is gone or not readable.
pub fn process_name(pid: u32) -> ApiResult<Option<String>> {
    imp::process_name(pid)
}

/// Dresses a window: no taskbar button, the focus rule of `style`, hidden
/// from screen capture (`WDA_EXCLUDEFROMCAPTURE`), no shadow for the HUD and
/// the pastille.
pub fn style_window(window: &tauri::WebviewWindow, style: WindowStyle) -> ApiResult<()> {
    imp::style_window(window, style)
}
