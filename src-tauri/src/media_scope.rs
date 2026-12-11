//! What the interface may read through the asset protocol: the audio of the
//! projects it was handed, file by file, instead of the whole disk.

use std::path::Path;
use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

static SCOPE: OnceLock<tauri::scope::fs::Scope> = OnceLock::new();

/// Called once at startup. Before it (and in tests) `allow` does nothing.
pub fn init(app: &AppHandle) {
    let _ = SCOPE.set(app.asset_protocol_scope());
}

/// Lets the interface play `path`, a track about to be named in an answer.
pub fn allow(path: &Path) {
    let Some(scope) = SCOPE.get() else {
        return;
    };
    if let Err(error) = scope.allow_file(path) {
        // No path in the logs: it carries the meeting's date or a file name.
        log::warn!("A track could not be opened to the player: {error}");
    }
}
