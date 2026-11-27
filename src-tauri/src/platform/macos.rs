// Filled later, for the macOS build (today: workstream R keeps the stubs).

//! macOS, and any system but Windows: nothing yet. Every call returns
//! `Unsupported`, which the callers treat as "no detection, no app match".

use super::{MicUser, WindowStyle};
use crate::api::modes::AppRef;
use crate::api::{ApiError, ApiErrorCode, ApiResult};

fn unavailable(what: &str) -> ApiError {
    ApiError::new(
        ApiErrorCode::Unsupported,
        format!("{what} is not available on macOS yet"),
    )
}

pub fn mic_users() -> ApiResult<Vec<MicUser>> {
    Err(unavailable("mic_users"))
}

pub fn foreground_app() -> ApiResult<Option<AppRef>> {
    Err(unavailable("foreground_app"))
}

pub fn running_apps() -> ApiResult<Vec<AppRef>> {
    Err(unavailable("running_apps"))
}

#[allow(dead_code)]
pub fn process_name(_pid: u32) -> ApiResult<Option<String>> {
    Err(unavailable("process_name"))
}

pub fn style_window(_window: &tauri::WebviewWindow, _style: WindowStyle) -> ApiResult<()> {
    Err(unavailable("style_window"))
}

pub fn window_rect(_app_id: &str) -> ApiResult<Option<super::ScreenRect>> {
    Err(unavailable("window_rect"))
}

pub fn selected_text() -> ApiResult<Option<String>> {
    Err(unavailable("selected_text"))
}
