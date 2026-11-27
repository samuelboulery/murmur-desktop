// Filled by workstream R (recording, meeting detection, window styles).

//! Windows: WASAPI sessions for the microphone, the Win32 window and process
//! APIs for the rest, UI Automation for the selected text. Every call that
//! needs COM initializes it on the calling thread and releases it before
//! returning (`Com`).

use std::collections::BTreeMap;

use ::windows::core::{Interface, BOOL, PWSTR};
use ::windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, RPC_E_CHANGED_MODE};
use ::windows::Win32::Media::Audio::{
    eCapture, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use ::windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use ::windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use ::windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use ::windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationTextPattern, UIA_TextPatternId,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GW_OWNER,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WDA_EXCLUDEFROMCAPTURE,
    WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use log::{debug, warn};

use super::{app_name, MicUser, ScreenRect, WindowStyle, MIN_CALL_WINDOW};
use crate::api::modes::AppRef;
use crate::api::{ApiError, ApiErrorCode, ApiResult};

/// Where Windows notes which apps use the microphone: one key per app, and
/// under `NonPackaged` one per executable path, `\` written `#`. An app
/// that holds the microphone now has `LastUsedTimeStop` at 0.
const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

fn failed(what: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ApiErrorCode::Internal, format!("{what}: {e}"))
}

/// COM on the calling thread for the length of one call. A thread already
/// in another apartment keeps it and is not released here.
struct Com {
    release: bool,
}

impl Com {
    fn init() -> ApiResult<Self> {
        // SAFETY: CoInitializeEx takes no pointer (reserved is None); every
        // success (S_OK, S_FALSE) is balanced by CoUninitialize in Drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self { release: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self { release: false })
        } else {
            Err(failed("COM could not start", hr.message()))
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.release {
            // SAFETY: matches the successful CoInitializeEx of `init`, on the
            // same thread (`Com` is neither Send nor shared).
            unsafe { CoUninitialize() };
        }
    }
}

/// A process handle closed on drop.
struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcess and is closed once.
        if let Err(e) = unsafe { CloseHandle(self.0) } {
            debug!("A process handle did not close: {e}");
        }
    }
}

/// The file name of a path, lowercase (`C:\...\Teams.exe`: `teams.exe`).
fn exe_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/', '#']).next()?.trim();
    (!name.is_empty()).then(|| name.to_lowercase())
}

fn app_ref(exe: String) -> AppRef {
    AppRef {
        name: app_name(&exe),
        id: exe,
    }
}

pub fn process_name(pid: u32) -> ApiResult<Option<String>> {
    if pid == 0 {
        return Ok(None);
    }
    // SAFETY: plain call; a refused or gone process is an error, not UB.
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => Process(handle),
        Err(e) => {
            debug!("Process {pid} not readable: {e}");
            return Ok(None);
        }
    };
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: `buffer` outlives the call and `len` holds its size in
    // characters, which the call lowers to what it wrote.
    let read = unsafe {
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    if let Err(e) = read {
        debug!("Process {pid} has no readable path: {e}");
        return Ok(None);
    }
    let path = String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())]);
    Ok(exe_name(&path))
}

/* ---------- microphone ---------- */

pub fn mic_users() -> ApiResult<Vec<MicUser>> {
    let own = std::process::id();
    match capture_sessions(own) {
        Ok(users) if !users.is_empty() => Ok(users),
        Ok(_) => consent_store_users(own),
        Err(e) => {
            debug!("Capture sessions not read, the registry answers: {e}");
            consent_store_users(own)
        }
    }
}

/// The active sessions of every capture endpoint, by process
/// (`IAudioSessionManager2`). Reads only: no stream is opened.
fn capture_sessions(own: u32) -> ApiResult<Vec<MicUser>> {
    let _com = Com::init()?;
    let mut by_pid: BTreeMap<u32, MicUser> = BTreeMap::new();
    // SAFETY: COM is initialized on this thread for the whole block; every
    // interface is a reference-counted smart pointer released on drop, and
    // no raw pointer is kept past a call.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| failed("No device enumerator", e))?;
        let devices = enumerator
            .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
            .map_err(|e| failed("Capture devices not listed", e))?;
        let count = devices
            .GetCount()
            .map_err(|e| failed("Capture devices", e))?;
        for i in 0..count {
            let Ok(device) = devices.Item(i) else {
                continue;
            };
            let manager: IAudioSessionManager2 = match device.Activate(CLSCTX_ALL, None) {
                Ok(manager) => manager,
                Err(e) => {
                    debug!("Capture device {i} has no session manager: {e}");
                    continue;
                }
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else {
                continue;
            };
            let Ok(n) = sessions.GetCount() else {
                continue;
            };
            for j in 0..n {
                let Ok(session) = sessions.GetSession(j) else {
                    continue;
                };
                if session.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(session) = session.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(pid) = session.GetProcessId() else {
                    continue;
                };
                if pid == 0 || pid == own || by_pid.contains_key(&pid) {
                    continue;
                }
                if let Ok(Some(exe)) = process_name(pid) {
                    by_pid.insert(
                        pid,
                        MicUser {
                            pid,
                            app: app_ref(exe),
                        },
                    );
                }
            }
        }
    }
    Ok(by_pid.into_values().collect())
}

/// The registry's answer: apps whose last use of the microphone has not
/// ended, kept only when such a process runs (a crashed app leaves its
/// entry open).
fn consent_store_users(own: u32) -> ApiResult<Vec<MicUser>> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let root = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(CONSENT_STORE)
        .map_err(|e| failed("The microphone consent store is not readable", e))?;
    let holds = |key: &RegKey| {
        let stop: u64 = key.get_value("LastUsedTimeStop").unwrap_or(1);
        let start: u64 = key.get_value("LastUsedTimeStart").unwrap_or(0);
        start != 0 && stop == 0
    };
    let mut names = Vec::new();
    if let Ok(unpackaged) = root.open_subkey("NonPackaged") {
        for path in unpackaged.enum_keys().flatten() {
            if unpackaged.open_subkey(&path).is_ok_and(|key| holds(&key)) {
                names.extend(exe_name(&path));
            }
        }
    }
    let running = running_processes();
    let own_name = process_name(own).ok().flatten();
    let mut users: Vec<MicUser> = Vec::new();
    for name in names {
        if Some(&name) == own_name.as_ref() || users.iter().any(|u| u.app.id == name) {
            continue;
        }
        if let Some((pid, _)) = running.iter().find(|(_, exe)| *exe == name) {
            users.push(MicUser {
                pid: *pid,
                app: app_ref(name),
            });
        }
    }
    Ok(users)
}

/// Every process by pid and lowercase executable name (ToolHelp).
fn running_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: the snapshot handle is closed by `Process`; the entry is
    // sized as the API requires before the first call.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let snapshot = Process(snapshot);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot.0, &mut entry).is_ok();
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            out.push((entry.th32ProcessID, name));
            more = Process32NextW(snapshot.0, &mut entry).is_ok();
        }
    }
    out
}

/* ---------- windows ---------- */

/// A top-level window as `EnumWindows` lists it.
struct TopWindow {
    hwnd: HWND,
    pid: u32,
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `Vec` that `top_windows` lends for the length
    // of the EnumWindows call, on this thread.
    let windows = unsafe { &mut *(lparam.0 as *mut Vec<TopWindow>) };
    let mut pid = 0u32;
    // SAFETY: `hwnd` comes from EnumWindows; `pid` outlives the call.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    windows.push(TopWindow { hwnd, pid });
    BOOL(1)
}

/// The visible top-level windows of apps: no owner, no tool window, a
/// title. Minimized ones included.
fn top_windows() -> Vec<TopWindow> {
    let mut all: Vec<TopWindow> = Vec::new();
    // SAFETY: `collect` only writes into `all`, which outlives the call.
    if let Err(e) = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) } {
        warn!("The windows could not be listed: {e}");
    }
    all.retain(|w| {
        // SAFETY: plain reads on a window handle; a closed window just
        // answers false or 0.
        unsafe {
            let ex = GetWindowLongPtrW(w.hwnd, GWL_EXSTYLE) as u32;
            IsWindowVisible(w.hwnd).as_bool()
                && GetWindow(w.hwnd, GW_OWNER).map_or(true, |owner| owner.is_invalid())
                && ex & WS_EX_TOOLWINDOW.0 == 0
                && GetWindowTextLengthW(w.hwnd) > 0
        }
    });
    all
}

pub fn foreground_app() -> ApiResult<Option<AppRef>> {
    // SAFETY: plain calls; `pid` outlives the second one.
    let pid = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return Ok(None);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid
    };
    Ok(process_name(pid)?.map(app_ref))
}

pub fn running_apps() -> ApiResult<Vec<AppRef>> {
    let own = std::process::id();
    let mut by_name: BTreeMap<String, AppRef> = BTreeMap::new();
    for window in top_windows() {
        if window.pid == own {
            continue;
        }
        if let Ok(Some(exe)) = process_name(window.pid) {
            by_name.entry(exe.clone()).or_insert_with(|| app_ref(exe));
        }
    }
    let mut apps: Vec<AppRef> = by_name.into_values().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

pub fn window_rect(app_id: &str) -> ApiResult<Option<ScreenRect>> {
    let id = app_id.trim().to_lowercase();
    let mut best: Option<ScreenRect> = None;
    for window in top_windows() {
        if process_name(window.pid).ok().flatten().as_deref() != Some(id.as_str()) {
            continue;
        }
        let mut rect = RECT::default();
        // SAFETY: `rect` outlives the call; the handle is a listed window.
        let read = unsafe {
            if IsIconic(window.hwnd).as_bool() {
                continue;
            }
            GetWindowRect(window.hwnd, &mut rect)
        };
        if read.is_err() {
            continue;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < MIN_CALL_WINDOW.0 || h < MIN_CALL_WINDOW.1 {
            continue;
        }
        if best.is_none_or(|(_, _, bw, bh)| w as i64 * h as i64 > bw as i64 * bh as i64) {
            best = Some((rect.left, rect.top, w, h));
        }
    }
    Ok(best)
}

/// The extended styles of a small window: never in the taskbar nor in
/// Alt+Tab, and never activated but for the carnet and the panneau, which
/// take the keyboard. The HUD lets clicks through.
fn extended_style(current: u32, style: WindowStyle) -> u32 {
    let mut ex = (current | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    match style {
        WindowStyle::Hud => ex |= WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0,
        WindowStyle::Pastille => ex |= WS_EX_NOACTIVATE.0,
        WindowStyle::Carnet | WindowStyle::Panneau => ex &= !WS_EX_NOACTIVATE.0,
    }
    ex
}

pub fn style_window(window: &tauri::WebviewWindow, style: WindowStyle) -> ApiResult<()> {
    let hwnd = window
        .hwnd()
        .map_err(|e| failed("The window has no handle", e))?;
    // SAFETY: `hwnd` is this app's live window; the calls only change its
    // styles and capture rule, then let it redraw its frame.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended_style(current, style) as isize);
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
        .map_err(|e| failed("The window's style did not apply", e))?;
        // Hidden from screen sharing, as on the Mac (`sharingType = .none`).
        // Windows before 10 2004 refuse it: logged, not fatal.
        if let Err(e) = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) {
            warn!("The window stays visible to screen capture: {e}");
        }
    }
    Ok(())
}

/* ---------- selected text ---------- */

/// How long UI Automation may wait for the focused app, in ms.
const UIA_TIMEOUT_MS: u32 = 500;

/// The focused element's selection through UI Automation's text pattern.
/// An app without the pattern, or nothing selected: `None`.
pub fn selected_text() -> ApiResult<Option<String>> {
    let _com = Com::init()?;
    // SAFETY: COM is initialized on this thread for the whole block; the
    // interfaces are smart pointers released on drop.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| failed("UI Automation is not available", e))?;
        // A hung app must not hold the dictation's start: short timeouts.
        if let Ok(bounded) = automation.cast::<IUIAutomation2>() {
            let _ = bounded.SetConnectionTimeout(UIA_TIMEOUT_MS);
            let _ = bounded.SetTransactionTimeout(UIA_TIMEOUT_MS);
        }
        let Ok(focused) = automation.GetFocusedElement() else {
            return Ok(None);
        };
        let Ok(pattern) =
            focused.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            return Ok(None);
        };
        let Ok(ranges) = pattern.GetSelection() else {
            return Ok(None);
        };
        let mut text = String::new();
        for i in 0..ranges.Length().unwrap_or(0) {
            if let Ok(part) = ranges.GetElement(i).and_then(|range| range.GetText(-1)) {
                text.push_str(&part.to_string());
            }
        }
        Ok((!text.trim().is_empty()).then_some(text))
    }
}
