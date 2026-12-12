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

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use log::{debug, warn};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_specta::Event;

use super::modes::AppRef;
use super::recording::{self, PastilleAnchor};
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::meetings::MeetingManager;
use crate::platform::{self, WindowStyle};

pub const MAIN_LABEL: &str = "main";
/// Handy's overlay, kept as the dictation HUD (workstream D).
#[allow(dead_code)]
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

/// The pastille's window, wider than the longest capsule, which the page
/// draws inside it on a transparent ground (`Pastille.taille`).
pub const PASTILLE_SIZE: (u32, u32) = (560, 42);
/// The tray panel (`VueMenu.largeur`; height as the page draws it at rest).
pub const PANNEAU_SIZE: (u32, u32) = (308, 434);
/// Space kept to a screen's edge (`Pastille.marge`).
const MARGIN: f64 = 6.0;
/// The pastille follows the call's window this often (`Pastille.suivre`).
const PLACE_EVERY: Duration = Duration::from_secs(1);
/// A click on the tray icon right after the panneau closed (on that very
/// click) closes it, not opens it again.
const PANNEAU_REOPEN: Duration = Duration::from_millis(300);

/* ---------- placement, in physical pixels, y down ---------- */

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    fn overlap(&self, o: &Rect) -> f64 {
        let w = self.right().min(o.right()) - self.x.max(o.x);
        let h = self.bottom().min(o.bottom()) - self.y.max(o.y);
        w.max(0.0) * h.max(0.0)
    }
}

/// `x` for a width `w` centered on `mid`, kept in `zone`.
fn clamp_x(mid: f64, w: f64, zone: &Rect, margin: f64) -> f64 {
    let min = zone.x + margin;
    (mid - w / 2.0).clamp(min, (zone.right() - w - margin).max(min))
}

fn cote(anchor: PastilleAnchor) -> i32 {
    match anchor {
        PastilleAnchor::TopLeft | PastilleAnchor::BottomLeft => -1,
        PastilleAnchor::TopRight | PastilleAnchor::BottomRight => 1,
        _ => 0,
    }
}

/// Where the pastille goes (`AncrePastille.origine` and `Pastille.origine`,
/// Pastille.swift). An anchor: against that edge of `zone`. `Auto`: centered
/// on the top edge of the call's window, just above it, or just inside when
/// there is no room above; top center of `zone` without a window. Never out
/// of `zone`.
pub(crate) fn pastille_origin(
    anchor: PastilleAnchor,
    zone: Rect,
    call: Option<Rect>,
    (w, h): (f64, f64),
    margin: f64,
) -> (f64, f64) {
    let top = zone.y + margin;
    let bottom = zone.bottom() - h - margin;
    if anchor != PastilleAnchor::Auto {
        let x = match cote(anchor) {
            -1 => zone.x + margin,
            1 => zone.right() - w - margin,
            _ => zone.x + zone.w / 2.0 - w / 2.0,
        };
        let high = matches!(
            anchor,
            PastilleAnchor::TopLeft | PastilleAnchor::TopCenter | PastilleAnchor::TopRight
        );
        return (x, if high { top } else { bottom });
    }
    let Some(f) = call else {
        return (zone.x + zone.w / 2.0 - w / 2.0, top);
    };
    let x = clamp_x(f.x + f.w / 2.0, w, &zone, margin);
    let mut y = f.y - h - margin;
    if y < top {
        y = f.y + margin;
    }
    (x, y.clamp(top, bottom.max(top)))
}

/// The anchor nearest to a point of `zone`: its third across, its half
/// down (`AncrePastille.proche`).
pub(crate) fn nearest_anchor((x, y): (f64, f64), zone: Rect) -> PastilleAnchor {
    let third = if x < zone.x + zone.w / 3.0 {
        0
    } else if x > zone.right() - zone.w / 3.0 {
        2
    } else {
        1
    };
    let high = y <= zone.y + zone.h / 2.0;
    match (high, third) {
        (true, 0) => PastilleAnchor::TopLeft,
        (true, 1) => PastilleAnchor::TopCenter,
        (true, _) => PastilleAnchor::TopRight,
        (false, 0) => PastilleAnchor::BottomLeft,
        (false, 1) => PastilleAnchor::BottomCenter,
        (false, _) => PastilleAnchor::BottomRight,
    }
}

/// Brings a frame back into `zone`, shrunk if needed: a frame kept from a
/// screen since unplugged stays reachable (`PanneauCarnet.ramener`).
pub(crate) fn bring_into(frame: Rect, zone: Rect, margin: f64) -> Rect {
    let w = frame.w.min(zone.w - 2.0 * margin);
    let h = frame.h.min(zone.h - 2.0 * margin);
    Rect {
        x: frame.x.max(zone.x + margin).min(zone.right() - w - margin),
        y: frame.y.max(zone.y + margin).min(zone.bottom() - h - margin),
        w,
        h,
    }
}

/// The carnet never moved: under the pastille, above it when there is no
/// room below, against its side (`PanneauCarnet.origine`).
pub(crate) fn carnet_origin(
    pastille: Rect,
    zone: Rect,
    (w, h): (f64, f64),
    align: i32,
    margin: f64,
) -> (f64, f64) {
    let wanted = match align {
        a if a < 0 => pastille.x,
        a if a > 0 => pastille.right() - w,
        _ => pastille.x + pastille.w / 2.0 - w / 2.0,
    };
    let x = clamp_x(wanted + w / 2.0, w, &zone, margin);
    let below = pastille.bottom();
    let y = if below + h <= zone.bottom() - margin {
        below
    } else {
        (pastille.y - h).max(zone.y + margin)
    };
    (x, y.max(zone.y + margin))
}

/// The panneau against the tray icon: above it when the taskbar is at the
/// bottom, below it otherwise (`PanneauMenu.origine`).
pub(crate) fn panel_origin(icon: Rect, zone: Rect, (w, h): (f64, f64), margin: f64) -> (f64, f64) {
    let x = clamp_x(icon.x + icon.w / 2.0, w, &zone, margin);
    let above = icon.y.min(zone.bottom()) - h - margin;
    let y = if above >= zone.y + margin {
        above
    } else {
        icon.bottom().max(zone.y) + margin
    };
    (
        x,
        y.clamp(
            zone.y + margin,
            (zone.bottom() - h - margin).max(zone.y + margin),
        ),
    )
}

/// A screen: its work area (without the taskbar) and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub work: Rect,
    pub scale: f64,
}

/// A kept carnet frame (logical pixels) on today's screens: the screen it
/// overlaps most (the first one when none), then brought into it.
pub(crate) fn restore_frame(frame: WindowFrame, screens: &[Screen]) -> Option<Rect> {
    let logical = |s: &Screen| Rect {
        x: s.work.x / s.scale,
        y: s.work.y / s.scale,
        w: s.work.w / s.scale,
        h: s.work.h / s.scale,
    };
    let wanted = Rect {
        x: frame.x,
        y: frame.y,
        w: frame.width,
        h: frame.height,
    };
    let screen = screens
        .iter()
        .max_by(|a, b| {
            logical(a)
                .overlap(&wanted)
                .total_cmp(&logical(b).overlap(&wanted))
        })
        .filter(|s| logical(s).overlap(&wanted) > 0.0)
        .or(screens.first())?;
    let physical = Rect {
        x: wanted.x * screen.scale,
        y: wanted.y * screen.scale,
        w: wanted.w * screen.scale,
        h: wanted.h * screen.scale,
    };
    Some(bring_into(physical, screen.work, MARGIN * screen.scale))
}

/* ---------- the windows ---------- */

#[derive(Default)]
struct Shown {
    pastille: bool,
    carnet: bool,
    last_place: Option<Instant>,
    /// Where the pastille was dropped, for this session (`ecranAncre`).
    dropped_on: Option<Rect>,
    /// The tray icon, from its last click.
    tray_icon: Option<Rect>,
    panneau_hidden_at: Option<Instant>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

/// Never held across a window call: those may wait for the main thread.
fn shown() -> MutexGuard<'static, Option<Shown>> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn with_shown<T>(f: impl FnOnce(&mut Shown) -> T) -> T {
    f(shown().get_or_insert_with(Shown::default))
}

fn internal(context: &str, e: impl std::fmt::Display) -> ApiError {
    warn!("{context}: {e}");
    ApiError::new(ApiErrorCode::Internal, format!("{context}: {e}"))
}

fn screens(app: &AppHandle) -> Vec<Screen> {
    match app.available_monitors() {
        Ok(monitors) => monitors
            .iter()
            .map(|m| {
                let area = m.work_area();
                Screen {
                    work: Rect {
                        x: area.position.x as f64,
                        y: area.position.y as f64,
                        w: area.size.width as f64,
                        h: area.size.height as f64,
                    },
                    scale: m.scale_factor(),
                }
            })
            .collect(),
        Err(e) => {
            warn!("The screens could not be listed: {e}");
            Vec::new()
        }
    }
}

/// The screen under a point, else the one under the cursor, else the first.
fn screen_at(app: &AppHandle, point: Option<(f64, f64)>) -> Option<Screen> {
    let all = screens(app);
    let cursor = app.cursor_position().ok().map(|p| (p.x, p.y));
    point
        .and_then(|p| all.iter().find(|s| s.work.contains(p)))
        .or_else(|| cursor.and_then(|p| all.iter().find(|s| s.work.contains(p))))
        .or(all.first())
        .copied()
}

/// The small window `label`, created hidden the first time.
fn ensure(app: &AppHandle, label: &str) -> ApiResult<WebviewWindow> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    let url = WebviewUrl::App(format!("index.html?fenetre={label}").into());
    let mut builder = WebviewWindowBuilder::new(app, label, url)
        .title("Klythi")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .maximizable(false)
        .minimizable(false)
        // Hidden from screen capture, as on the Mac (`sharingType = .none`).
        .content_protected(true)
        .visible(false);
    let style = match label {
        PASTILLE_LABEL => {
            builder = builder
                .inner_size(PASTILLE_SIZE.0 as f64, PASTILLE_SIZE.1 as f64)
                .resizable(false)
                .shadow(false)
                .focusable(false)
                .focused(false);
            WindowStyle::Pastille
        }
        CARNET_LABEL => {
            builder = builder
                .inner_size(CARNET_DEFAULT_SIZE.0 as f64, CARNET_DEFAULT_SIZE.1 as f64)
                .min_inner_size(CARNET_MIN_SIZE.0 as f64, CARNET_MIN_SIZE.1 as f64)
                .resizable(true);
            WindowStyle::Carnet
        }
        PANNEAU_LABEL => {
            builder = builder
                .inner_size(PANNEAU_SIZE.0 as f64, PANNEAU_SIZE.1 as f64)
                .resizable(false)
                .shadow(false);
            WindowStyle::Panneau
        }
        other => {
            return Err(ApiError::new(
                ApiErrorCode::InvalidInput,
                format!("{other} is not a window klythi creates here"),
            ))
        }
    };
    if let Some(data) = crate::portable::data_dir() {
        builder = builder.data_directory(data.join("webview"));
    }
    let window = builder
        .build()
        .map_err(|e| internal(&format!("The {label} window could not open"), e))?;
    if let Err(e) = platform::style_window(&window, style) {
        if e.code == ApiErrorCode::Unsupported {
            debug!("The {label} window keeps Tauri's style: {e}");
        } else {
            warn!("The {label} window could not be styled: {e}");
        }
    }
    Ok(window)
}

fn move_to(window: &WebviewWindow, (x, y): (f64, f64)) {
    let target = PhysicalPosition::new(x.round() as i32, y.round() as i32);
    // Only a real move: the page reads its window's moves.
    if window.outer_position().ok() != Some(target) {
        if let Err(e) = window.set_position(target) {
            warn!("The {} window could not move: {e}", window.label());
        }
    }
}

fn hide(window: &WebviewWindow) {
    if let Err(e) = window.hide() {
        warn!("The {} window could not hide: {e}", window.label());
    }
}

fn anchor(app: &AppHandle) -> PastilleAnchor {
    crate::settings::get_settings(app)
        .klythi
        .meeting
        .pastille_anchor
}

/// Puts the pastille where it belongs (`Pastille.placer`). Returns its frame.
fn place_pastille(
    app: &AppHandle,
    window: &WebviewWindow,
    target: Option<&AppRef>,
) -> Option<Rect> {
    let anchor = anchor(app);
    let call = target.and_then(|app_ref| match platform::window_rect(&app_ref.id) {
        Ok(rect) => rect.map(|(x, y, w, h)| Rect {
            x: x as f64,
            y: y as f64,
            w: w as f64,
            h: h as f64,
        }),
        Err(e) => {
            debug!("The call's window is not known: {e}");
            None
        }
    });
    let dropped = with_shown(|s| s.dropped_on);
    let all = screens(app);
    let screen = match (anchor, dropped) {
        (a, Some(work)) if a != PastilleAnchor::Auto => {
            all.iter().find(|s| s.work == work).copied()
        }
        _ => None,
    }
    .or_else(|| call.and_then(|c| all.iter().find(|s| s.work.contains(c.center())).copied()))
    .or_else(|| screen_at(app, None))?;
    let size = (
        PASTILLE_SIZE.0 as f64 * screen.scale,
        PASTILLE_SIZE.1 as f64 * screen.scale,
    );
    let (x, y) = pastille_origin(anchor, screen.work, call, size, MARGIN * screen.scale);
    move_to(window, (x, y));
    Some(Rect {
        x,
        y,
        w: size.0,
        h: size.1,
    })
}

fn place_carnet(app: &AppHandle, carnet: &WebviewWindow, pastille: Option<Rect>) {
    let kept = crate::settings::get_settings(app)
        .klythi
        .meeting
        .carnet_frame;
    let all = screens(app);
    if let Some(frame) = kept.and_then(|f| restore_frame(f, &all)) {
        move_to(carnet, (frame.x, frame.y));
        let size = tauri::PhysicalSize::new(frame.w.round() as u32, frame.h.round() as u32);
        if carnet.inner_size().ok() != Some(size) {
            if let Err(e) = carnet.set_size(size) {
                warn!("The carnet could not take its kept size: {e}");
            }
        }
        return;
    }
    let Some(pastille) = pastille else {
        return;
    };
    let Some(screen) = screen_at(app, Some(pastille.center())) else {
        return;
    };
    let size = (
        CARNET_DEFAULT_SIZE.0 as f64 * screen.scale,
        CARNET_DEFAULT_SIZE.1 as f64 * screen.scale,
    );
    // The capsule is drawn 2 px inside the pastille's window, top and bottom.
    let capsule = Rect {
        y: pastille.y + 2.0 * screen.scale,
        h: pastille.h - 4.0 * screen.scale,
        ..pastille
    };
    let origin = carnet_origin(
        capsule,
        screen.work,
        size,
        cote(anchor(app)),
        MARGIN * screen.scale,
    );
    move_to(carnet, origin);
}

/// Keeps the carnet's frame for the next opening (`PanneauCarnet.retenir`).
fn keep_carnet_frame(app: &AppHandle, carnet: &WebviewWindow) {
    let (Ok(position), Ok(size), Ok(scale)) = (
        carnet.outer_position(),
        carnet.inner_size(),
        carnet.scale_factor(),
    ) else {
        return;
    };
    let frame = WindowFrame {
        x: position.x as f64 / scale,
        y: position.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
    };
    if frame.width >= CARNET_MIN_SIZE.0 as f64 && frame.height >= CARNET_MIN_SIZE.1 as f64 {
        recording::update_meeting_settings(app, |meeting| meeting.carnet_frame = Some(frame));
    }
}

fn show_carnet(app: &AppHandle) -> ApiResult<()> {
    let carnet = ensure(app, CARNET_LABEL)?;
    let pastille = app
        .get_webview_window(PASTILLE_LABEL)
        .and_then(|p| Some((p.outer_position().ok()?, p.outer_size().ok()?)))
        .map(|(p, s)| Rect {
            x: p.x as f64,
            y: p.y as f64,
            w: s.width as f64,
            h: s.height as f64,
        });
    place_carnet(app, &carnet, pastille);
    carnet
        .show()
        .map_err(|e| internal("The carnet could not show", e))?;
    // It takes the keyboard (`makeKeyAndOrderFront`).
    if let Err(e) = carnet.set_focus() {
        warn!("The carnet did not take the focus: {e}");
    }
    with_shown(|s| s.carnet = true);
    Ok(())
}

fn hide_carnet(app: &AppHandle) {
    if let Some(carnet) = app.get_webview_window(CARNET_LABEL) {
        keep_carnet_frame(app, &carnet);
        hide(&carnet);
    }
    with_shown(|s| s.carnet = false);
}

/// Called by the meeting watch, off the main thread, four times a second:
/// shows, places and hides the pastille and the carnet as their state says.
pub(crate) fn sync_meeting_windows(
    app: &AppHandle,
    visible: bool,
    target: Option<&AppRef>,
    carnet_open: bool,
) {
    let (was_shown, carnet_shown, place_due) = with_shown(|s| {
        (
            s.pastille,
            s.carnet,
            s.last_place.is_none_or(|at| at.elapsed() >= PLACE_EVERY),
        )
    });
    if !visible {
        if was_shown {
            if let Some(window) = app.get_webview_window(PASTILLE_LABEL) {
                hide(&window);
            }
            with_shown(|s| s.pastille = false);
        }
        if carnet_shown {
            hide_carnet(app);
        }
        return;
    }
    let window = match ensure(app, PASTILLE_LABEL) {
        Ok(window) => window,
        Err(e) => {
            warn!("No pastille: {e}");
            return;
        }
    };
    if place_due || !was_shown {
        place_pastille(app, &window, target);
        with_shown(|s| s.last_place = Some(Instant::now()));
    }
    if !was_shown {
        // Never takes the focus: the call keeps the keyboard.
        if let Err(e) = window.show() {
            warn!("The pastille could not show: {e}");
        }
        with_shown(|s| s.pastille = true);
    }
    if carnet_shown && !carnet_open {
        hide_carnet(app);
    } else if carnet_open && !carnet_shown {
        if let Err(e) = show_carnet(app) {
            warn!("{e}");
        }
    }
}

/// The tray icon was clicked: the panneau opens next to it, or closes.
pub(crate) fn toggle_panneau(app: &AppHandle, icon: Option<Rect>) {
    let (just_hidden, icon) = with_shown(|s| {
        if icon.is_some() {
            s.tray_icon = icon;
        }
        (
            s.panneau_hidden_at
                .is_some_and(|at| at.elapsed() < PANNEAU_REOPEN),
            s.tray_icon,
        )
    });
    if let Some(window) = app.get_webview_window(PANNEAU_LABEL) {
        if window.is_visible().unwrap_or(false) {
            hide_panneau(app);
            return;
        }
    }
    if just_hidden {
        return;
    }
    if let Err(e) = show_panneau(app, icon) {
        warn!("{e}");
    }
}

fn show_panneau(app: &AppHandle, icon: Option<Rect>) -> ApiResult<()> {
    let window = ensure(app, PANNEAU_LABEL)?;
    if let Some(screen) = screen_at(app, icon.map(|i| i.center())) {
        let size = (
            PANNEAU_SIZE.0 as f64 * screen.scale,
            PANNEAU_SIZE.1 as f64 * screen.scale,
        );
        // Without the icon's place: the corner of the clock, bottom right.
        let icon = icon.unwrap_or(Rect {
            x: screen.work.right() - size.0 / 2.0,
            y: screen.work.bottom(),
            w: 0.0,
            h: 0.0,
        });
        move_to(
            &window,
            panel_origin(icon, screen.work, size, MARGIN * screen.scale),
        );
    }
    window
        .show()
        .map_err(|e| internal("The panneau could not show", e))?;
    if let Err(e) = window.set_focus() {
        warn!("The panneau did not take the focus: {e}");
    }
    Ok(())
}

fn hide_panneau(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANNEAU_LABEL) {
        hide(&window);
    }
    with_shown(|s| s.panneau_hidden_at = Some(Instant::now()));
}

fn show_main(app: &AppHandle) -> ApiResult<()> {
    let main = app
        .get_webview_window(MAIN_LABEL)
        .ok_or_else(|| ApiError::new(ApiErrorCode::Internal, "The main window is missing"))?;
    if let Err(e) = main.unminimize() {
        warn!("The main window could not unminimize: {e}");
    }
    main.show()
        .map_err(|e| internal("The main window could not show", e))?;
    if let Err(e) = main.set_focus() {
        warn!("The main window did not take the focus: {e}");
    }
    #[cfg(target_os = "macos")]
    if let Err(e) = app.set_activation_policy(tauri::ActivationPolicy::Regular) {
        warn!("Failed to set the activation policy to Regular: {e}");
    }
    Ok(())
}

/// Shows the main window in front and, with a route, emits `NavigateTo`.
/// Closes the panneau when it is open.
#[tauri::command]
#[specta::specta]
pub async fn open_main_window(app: AppHandle, route: Option<MainRoute>) -> ApiResult<()> {
    hide_panneau(&app);
    show_main(&app)?;
    if let Some(route) = route {
        if let Err(e) = (NavigateTo { route }).emit(&app) {
            warn!("Failed to emit NavigateTo: {e}");
        }
    }
    Ok(())
}

/// Shows a small window. `Carnet`: only while recording (`InvalidInput`
/// otherwise), and emits `PastilleState` (`notebook_open`). `Hud` and
/// `Pastille` are driven by Rust: `InvalidInput`. `Main`: as
/// `open_main_window(None)`.
#[tauri::command]
#[specta::specta]
pub async fn open_window(app: AppHandle, window: AppWindow) -> ApiResult<()> {
    match window {
        AppWindow::Main => open_main_window(app, None).await,
        AppWindow::Hud | AppWindow::Pastille => Err(ApiError::new(
            ApiErrorCode::InvalidInput,
            "This window is shown by klythi itself",
        )),
        AppWindow::Carnet => {
            recording::set_notebook_open(&app, true)?;
            show_carnet(&app)
        }
        AppWindow::Panneau => {
            let icon = with_shown(|s| s.tray_icon);
            show_panneau(&app, icon)
        }
    }
}

/// Hides a window (Esc in the carnet and the panneau). Hiding `Main` keeps
/// the app in the tray. Hiding the pastille while recording is
/// `InvalidInput`.
#[tauri::command]
#[specta::specta]
pub async fn close_window(app: AppHandle, window: AppWindow) -> ApiResult<()> {
    match window {
        AppWindow::Main => {
            if let Some(main) = app.get_webview_window(MAIN_LABEL) {
                hide(&main);
            }
            Ok(())
        }
        AppWindow::Hud => Err(ApiError::new(
            ApiErrorCode::InvalidInput,
            "The dictation HUD is shown and hidden by the dictation",
        )),
        AppWindow::Pastille => {
            let recording = app
                .try_state::<Arc<MeetingManager>>()
                .is_some_and(|m| m.is_recording());
            if recording {
                return Err(ApiError::new(
                    ApiErrorCode::InvalidInput,
                    "The pastille stays while recording",
                ));
            }
            // What it announced is put away; the watch then hides it.
            recording::dismiss_pastille(app)
        }
        AppWindow::Carnet => {
            hide_carnet(&app);
            recording::set_notebook_open(&app, false)
        }
        AppWindow::Panneau => {
            hide_panneau(&app);
            Ok(())
        }
    }
}

/// The pastille was dropped after a drag: it snaps to the nearest anchor
/// (thirds across, halves down, as on the Mac), which is saved in
/// `MeetingSettings::pastille_anchor` and returned. Emits
/// `KlythiSettingsChanged`.
#[tauri::command]
#[specta::specta]
pub async fn pastille_drag_ended(app: AppHandle) -> ApiResult<PastilleAnchor> {
    let cursor = app
        .cursor_position()
        .map_err(|e| internal("The cursor could not be read", e))?;
    let point = (cursor.x, cursor.y);
    let screen = screen_at(&app, Some(point))
        .ok_or_else(|| ApiError::new(ApiErrorCode::Internal, "No screen"))?;
    let anchor = nearest_anchor(point, screen.work);
    recording::update_meeting_settings(&app, |meeting| meeting.pastille_anchor = anchor);
    // Placed again at once, on the screen it was dropped on.
    with_shown(|s| {
        s.dropped_on = Some(screen.work);
        s.last_place = None;
    });
    Ok(anchor)
}

/// Quits the app (the panneau's "Quitter"), as the tray menu does: a meeting
/// being recorded is stopped and kept for its recovery note first.
#[tauri::command]
#[specta::specta]
pub fn quit_app(app: AppHandle) -> ApiResult<()> {
    if let Some(meetings) = app.try_state::<Arc<MeetingManager>>() {
        meetings.close();
    }
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONE: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 875.0,
    };
    const T: (f64, f64) = (460.0, 42.0);

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    // The Mac's cases (`Pastille.verifier`), y counted from the top here.
    #[test]
    fn the_pastille_sits_on_the_call_or_its_anchor() {
        let auto = PastilleAnchor::Auto;
        assert_eq!(
            pastille_origin(auto, ZONE, None, T, 6.0),
            (490.0, 6.0),
            "top center"
        );
        // Window from y 275 (Cocoa 100..600): just above its top edge.
        let call = rect(200.0, 275.0, 800.0, 500.0);
        assert_eq!(
            pastille_origin(auto, ZONE, Some(call), T, 6.0),
            (370.0, 227.0)
        );
        // Window against the top: inside, under its edge.
        let high = rect(200.0, 0.0, 800.0, 500.0);
        assert_eq!(
            pastille_origin(auto, ZONE, Some(high), T, 6.0),
            (370.0, 6.0)
        );
        let right = rect(1300.0, 475.0, 400.0, 300.0);
        assert_eq!(pastille_origin(auto, ZONE, Some(right), T, 6.0).0, 974.0);
        assert_eq!(
            pastille_origin(PastilleAnchor::TopRight, ZONE, Some(call), T, 6.0),
            (974.0, 6.0)
        );
        assert_eq!(
            pastille_origin(PastilleAnchor::BottomLeft, ZONE, None, T, 6.0),
            (6.0, 827.0)
        );
        assert_eq!(
            pastille_origin(PastilleAnchor::BottomCenter, ZONE, None, T, 6.0),
            (490.0, 827.0)
        );
    }

    #[test]
    fn a_dropped_pastille_snaps_to_the_nearest_anchor() {
        assert_eq!(nearest_anchor((100.0, 75.0), ZONE), PastilleAnchor::TopLeft);
        assert_eq!(
            nearest_anchor((720.0, 438.0), ZONE),
            PastilleAnchor::BottomCenter
        );
        assert_eq!(
            nearest_anchor((1400.0, 437.0), ZONE),
            PastilleAnchor::TopRight
        );
        for anchor in [
            PastilleAnchor::TopLeft,
            PastilleAnchor::TopCenter,
            PastilleAnchor::TopRight,
            PastilleAnchor::BottomLeft,
            PastilleAnchor::BottomCenter,
            PastilleAnchor::BottomRight,
        ] {
            let (x, y) = pastille_origin(anchor, ZONE, None, T, 6.0);
            assert_eq!(nearest_anchor((x + T.0 / 2.0, y + T.1 / 2.0), ZONE), anchor);
        }
    }

    #[test]
    fn a_kept_frame_comes_back_into_a_visible_screen() {
        // Kept on a second screen, now unplugged: back on the first one.
        let screens = [Screen {
            work: rect(0.0, 0.0, 1920.0, 1040.0),
            scale: 1.0,
        }];
        let gone = WindowFrame {
            x: 2500.0,
            y: 300.0,
            width: 380.0,
            height: 460.0,
        };
        let back = restore_frame(gone, &screens).unwrap();
        assert_eq!(back, rect(1534.0, 300.0, 380.0, 460.0));
        // Larger than the screen: shrunk into it.
        let huge = WindowFrame {
            x: -50.0,
            y: -50.0,
            width: 4000.0,
            height: 3000.0,
        };
        assert_eq!(
            restore_frame(huge, &screens).unwrap(),
            rect(6.0, 6.0, 1908.0, 1028.0)
        );
        // On a scaled screen, logical frames become physical pixels.
        let hidpi = [Screen {
            work: rect(0.0, 0.0, 2880.0, 1752.0),
            scale: 2.0,
        }];
        let kept = WindowFrame {
            x: 100.0,
            y: 100.0,
            width: 380.0,
            height: 460.0,
        };
        assert_eq!(
            restore_frame(kept, &hidpi).unwrap(),
            rect(200.0, 200.0, 760.0, 920.0)
        );
        assert_eq!(restore_frame(kept, &[]), None);
    }

    #[test]
    fn the_carnet_opens_under_the_pastille_and_the_panneau_by_the_tray() {
        let size = (380.0, 460.0);
        let pastille = rect(490.0, 8.0, 460.0, 38.0);
        assert_eq!(carnet_origin(pastille, ZONE, size, 0, 6.0), (530.0, 46.0));
        assert_eq!(carnet_origin(pastille, ZONE, size, -1, 6.0).0, 490.0);
        // No room below: above.
        let low = rect(490.0, 829.0, 460.0, 38.0);
        assert_eq!(carnet_origin(low, ZONE, size, 0, 6.0).1, 369.0);
        // Taskbar at the bottom: above the icon; at the top: below.
        let zone = rect(0.0, 0.0, 1920.0, 1040.0);
        let icon = rect(1700.0, 1048.0, 24.0, 24.0);
        assert_eq!(
            panel_origin(icon, zone, (308.0, 434.0), 6.0),
            (1558.0, 600.0)
        );
        let zone_top = rect(0.0, 40.0, 1920.0, 1040.0);
        let icon_top = rect(1900.0, 8.0, 24.0, 24.0);
        assert_eq!(
            panel_origin(icon_top, zone_top, (308.0, 434.0), 6.0),
            (1606.0, 46.0)
        );
    }

    #[test]
    fn a_window_reaches_the_interface_as_its_label() {
        assert_eq!(serde_json::to_value(AppWindow::Hud).unwrap(), HUD_LABEL);
        assert_eq!(
            serde_json::to_value(AppWindow::Carnet).unwrap(),
            CARNET_LABEL
        );
    }
}
