//! What macOS lets klythi do: the microphone, Accessibility (the shortcut
//! and the typing), and the other apps' sound for meetings. The first-launch
//! screen reads them, asks, and sends the user to System Settings when only
//! System Settings can change the answer. Windows and Linux answer
//! `supported: false`: their microphone has its own check
//! (`get_windows_microphone_permission_status`).

use serde::{Deserialize, Serialize};
use specta::Type;

use super::ApiResult;

/// The system's answer for one permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Granted,
    /// Refused, or restricted by a profile: only System Settings can change it.
    Denied,
    /// Never asked: asking shows the system's prompt.
    NotAsked,
    /// The system did not tell.
    Unknown,
}

/// The three permissions klythi needs on macOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MacPermission {
    Microphone,
    /// Reads the global shortcut and types the text into the app in front.
    /// macOS has no "never asked" here: missing reads as `not_asked`.
    Accessibility,
    /// The other apps' sound, the meeting's "Autres" track (process tap,
    /// macOS 14.2 and later). Optional: dictation works without it, and
    /// macOS asks on the first meeting recording.
    SystemAudio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MacPermissions {
    /// False off macOS; every field is then `granted`.
    pub supported: bool,
    pub microphone: Access,
    pub accessibility: Access,
    pub system_audio: Access,
}

/// Reads the three answers without prompting.
#[tauri::command]
#[specta::specta]
pub async fn get_macos_permissions() -> MacPermissions {
    imp::read()
}

/// Shows the system's prompt: the microphone's while it was never asked,
/// Accessibility's (which also lists klythi in System Settings). Any other
/// case opens System Settings at the permission's pane, the only place the
/// answer can change. `unsupported` off macOS.
#[tauri::command]
#[specta::specta]
pub async fn request_macos_permission(permission: MacPermission) -> ApiResult<()> {
    imp::request(permission).await
}

/// Opens System Settings at the permission's pane (Privacy & Security).
/// `unsupported` off macOS.
#[tauri::command]
#[specta::specta]
pub fn open_macos_privacy_settings(permission: MacPermission) -> ApiResult<()> {
    imp::open_settings(permission)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{c_char, c_int, c_void};

    use log::warn;
    use objc2::msg_send;
    use objc2::runtime::AnyClass;
    use objc2_foundation::NSString;

    use super::{Access, MacPermission, MacPermissions};
    use crate::api::{ApiError, ApiErrorCode, ApiResult};

    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {
        static AVMediaTypeAudio: &'static NSString;
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    // libSystem, always linked.
    extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    const RTLD_LAZY: c_int = 0x1;

    /// `AVAuthorizationStatus`: 0 not determined, 1 restricted, 2 denied,
    /// 3 authorized.
    fn microphone() -> Access {
        let Some(class) = AnyClass::get(c"AVCaptureDevice") else {
            warn!("AVCaptureDevice is not loaded: the microphone permission is unknown");
            return Access::Unknown;
        };
        // SAFETY: `authorizationStatusForMediaType:` is a class method taking
        // an AVMediaType (an NSString, the framework's constant, alive for the
        // process) and returning an NSInteger.
        let status: isize =
            unsafe { msg_send![class, authorizationStatusForMediaType: AVMediaTypeAudio] };
        match status {
            0 => Access::NotAsked,
            1 | 2 => Access::Denied,
            3 => Access::Granted,
            _ => Access::Unknown,
        }
    }

    fn accessibility() -> Access {
        // SAFETY: plain call, no argument.
        if unsafe { AXIsProcessTrusted() } {
            Access::Granted
        } else {
            Access::NotAsked
        }
    }

    /// `TCCAccessPreflight(kTCCServiceAudioCapture)`, as Apple's own sample
    /// for process taps reads it: the framework has no public call. 0
    /// granted, 1 denied, anything else not asked yet.
    fn system_audio() -> Access {
        type Preflight = unsafe extern "C" fn(*const c_void, *const c_void) -> c_int;
        // SAFETY: dlopen and dlsym take NUL-terminated strings; a null
        // answer is handled. The symbol has the C signature `Preflight`
        // (CFStringRef service, CFDictionaryRef options) -> int.
        unsafe {
            let handle = dlopen(
                c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC".as_ptr(),
                RTLD_LAZY,
            );
            if handle.is_null() {
                return Access::Unknown;
            }
            let symbol = dlsym(handle, c"TCCAccessPreflight".as_ptr());
            if symbol.is_null() {
                return Access::Unknown;
            }
            let preflight: Preflight = std::mem::transmute(symbol);
            let service = NSString::from_str("kTCCServiceAudioCapture");
            let service: *const c_void = (&*service as *const NSString).cast();
            match preflight(service, std::ptr::null()) {
                0 => Access::Granted,
                1 => Access::Denied,
                _ => Access::NotAsked,
            }
        }
    }

    pub fn read() -> MacPermissions {
        MacPermissions {
            supported: true,
            microphone: microphone(),
            accessibility: accessibility(),
            system_audio: system_audio(),
        }
    }

    pub async fn request(permission: MacPermission) -> ApiResult<()> {
        match permission {
            MacPermission::Microphone if microphone() == Access::NotAsked => {
                tauri_plugin_macos_permissions::request_microphone_permission()
                    .await
                    .map_err(|e| ApiError::new(ApiErrorCode::Internal, e))
            }
            MacPermission::Accessibility if accessibility() != Access::Granted => {
                tauri_plugin_macos_permissions::request_accessibility_permission().await;
                Ok(())
            }
            _ => open_settings(permission),
        }
    }

    pub fn open_settings(permission: MacPermission) -> ApiResult<()> {
        let pane = match permission {
            MacPermission::Microphone => "Privacy_Microphone",
            MacPermission::Accessibility => "Privacy_Accessibility",
            // "Screen & System Audio Recording": its lower list, "System
            // Audio Recording Only", is where klythi shows.
            MacPermission::SystemAudio => "Privacy_ScreenCapture",
        };
        std::process::Command::new("open")
            .arg(format!(
                "x-apple.systempreferences:com.apple.preference.security?{pane}"
            ))
            .spawn()
            .map(|_| ())
            .map_err(|e| {
                ApiError::new(
                    ApiErrorCode::Internal,
                    format!("System Settings did not open: {e}"),
                )
            })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{Access, MacPermission, MacPermissions};
    use crate::api::{ApiError, ApiErrorCode, ApiResult};

    fn unsupported() -> ApiError {
        ApiError::new(
            ApiErrorCode::Unsupported,
            "macOS permissions exist on macOS only",
        )
    }

    pub fn read() -> MacPermissions {
        MacPermissions {
            supported: false,
            microphone: Access::Granted,
            accessibility: Access::Granted,
            system_audio: Access::Granted,
        }
    }

    pub async fn request(_permission: MacPermission) -> ApiResult<()> {
        Err(unsupported())
    }

    pub fn open_settings(_permission: MacPermission) -> ApiResult<()> {
        Err(unsupported())
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn off_macos_nothing_is_missing_and_nothing_can_be_asked() {
        let read = imp::read();
        assert!(!read.supported);
        assert_eq!(read.microphone, Access::Granted);
        assert_eq!(read.accessibility, Access::Granted);
        assert_eq!(read.system_audio, Access::Granted);
        let error = imp::open_settings(MacPermission::Microphone).unwrap_err();
        assert_eq!(error.code, crate::api::ApiErrorCode::Unsupported);
    }

    #[test]
    fn the_interface_reads_snake_case() {
        let json = serde_json::to_value(imp::read()).unwrap();
        assert_eq!(json["system_audio"], "granted");
        assert_eq!(
            serde_json::to_value(MacPermission::SystemAudio).unwrap(),
            "system_audio"
        );
        assert_eq!(serde_json::to_value(Access::NotAsked).unwrap(), "not_asked");
    }
}
