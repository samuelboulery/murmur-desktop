// Filled by workstream R (recording, meeting detection, window styles).

//! Windows: WASAPI sessions for the microphone, the Win32 window and process
//! APIs for the rest. Stubs for now.

use super::{MicUser, WindowStyle};
use crate::api::modes::AppRef;
use crate::api::{not_implemented, ApiResult};

pub fn mic_users() -> ApiResult<Vec<MicUser>> {
    Err(not_implemented("platform::mic_users"))
}

pub fn foreground_app() -> ApiResult<Option<AppRef>> {
    Err(not_implemented("platform::foreground_app"))
}

pub fn running_apps() -> ApiResult<Vec<AppRef>> {
    Err(not_implemented("platform::running_apps"))
}

pub fn process_name(_pid: u32) -> ApiResult<Option<String>> {
    Err(not_implemented("platform::process_name"))
}

pub fn style_window(_window: &tauri::WebviewWindow, _style: WindowStyle) -> ApiResult<()> {
    Err(not_implemented("platform::style_window"))
}
