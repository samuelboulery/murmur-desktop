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

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use log::{debug, warn};
use murmur_core::modes::{self as core, Answer, Applied, DictationContext, Prepared};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Listener, Manager};
use tauri_specta::Event;

use super::modes::{self, AppRef, Mode, ModeProcessing};
use super::ApiResult;
use crate::settings::{AppSettings, ShortcutActivation};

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
    /// Id of the mode of this dictation, raw ones included, for marking it
    /// in the list of modes (`mode_list`). `None` when hidden.
    pub mode_id: Option<String>,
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
    Ok(hud().clone())
}

// ---------------------------------------------------------------------------
// The HUD, driven by the dictation (`actions.rs`) and the overlay
// (`overlay.rs`: hide and notices).

static HUD: Mutex<HudState> = Mutex::new(HudState::HIDDEN);
/// Bumped by each `mode_list` and each error, so that a late timer leaves a
/// newer one alone.
static MODE_LIST_GENERATION: AtomicU64 = AtomicU64::new(0);
static ERROR_GENERATION: AtomicU64 = AtomicU64::new(0);

fn hud() -> MutexGuard<'static, HudState> {
    HUD.lock().unwrap_or_else(PoisonError::into_inner)
}

impl HudState {
    const HIDDEN: HudState = HudState {
        phase: HudPhase::Hidden,
        mode_name: None,
        mode_id: None,
        preview: None,
        mode_list: false,
        listening_since_ms: None,
        audio_ms: None,
    };
}

/// Applies `change` and, when the state moved, sends it to every window,
/// under the lock so that the last event is always the state.
fn change(app: &AppHandle, change: impl FnOnce(&mut HudState)) {
    let moved = {
        let mut state = hud();
        let before = state.clone();
        change(&mut state);
        let moved = *state != before;
        if moved {
            if let Err(e) = state.clone().emit(app) {
                warn!("Failed to emit HudState: {e}");
            }
        }
        moved
    };
    // Transcribing and formatting make the engine busy.
    if moved {
        refresh_engine(app);
    }
}

/// The name the HUD shows for a mode: none for raw text (`Coordinateur`,
/// `fenetre.mode`).
fn chip(mode: Option<&Mode>) -> Option<String> {
    mode.filter(|m| m.processing != ModeProcessing::Raw)
        .map(|m| m.name.clone())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn listening(state: &mut HudState, mode: Option<&Mode>, locked: bool, now_ms: i64) {
    *state = HudState {
        phase: HudPhase::Listening { locked },
        mode_name: chip(mode),
        mode_id: mode.map(|m| m.id.clone()),
        listening_since_ms: Some(now_ms),
        ..HudState::HIDDEN
    };
}

/// Key up: the speech model finishes. The mode chip stays, the timer stops.
pub(crate) fn hud_transcribing(app: &AppHandle) {
    change(app, |s| {
        s.phase = HudPhase::Transcribing;
        s.mode_list = false;
    });
}

/// The length of the sound, once the recording is in.
pub(crate) fn hud_audio_ms(app: &AppHandle, audio_ms: i64) {
    change(app, |s| s.audio_ms = Some(audio_ms));
}

/// The mode's text model works (`FenetreEtat.traitement`).
pub(crate) fn hud_formatting(app: &AppHandle) {
    change(app, |s| s.phase = HudPhase::Formatting);
}

/// The key was tapped: recording stays on until the next press.
pub(crate) fn hud_locked(app: &AppHandle) {
    change(app, |s| {
        if let HudPhase::Listening { locked } = &mut s.phase {
            *locked = true;
        }
    });
}

/// Nothing on screen (`overlay::hide_recording_overlay`).
pub(crate) fn hud_hidden(app: &AppHandle) {
    change(app, |s| *s = HudState::HIDDEN);
}

/// A message already worded for the user, for `HUD_ERROR_SECS`
/// (`FenetreEtat.erreur`), then hidden unless something newer came.
pub(crate) fn hud_error(app: &AppHandle, message: String) {
    let generation = ERROR_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    change(app, |s| {
        *s = HudState {
            phase: HudPhase::Error { message },
            mode_name: s.mode_name.take(),
            mode_id: s.mode_id.take(),
            ..HudState::HIDDEN
        }
    });
    let app = app.clone();
    spawn_named("hud-error", move || {
        std::thread::sleep(Duration::from_secs(HUD_ERROR_SECS));
        if ERROR_GENERATION.load(Ordering::SeqCst) == generation {
            change(&app, |s| {
                if matches!(s.phase, HudPhase::Error { .. }) {
                    *s = HudState::HIDDEN;
                }
            });
        }
    });
}

/// The text recognized so far, with the user's replacements as on the Mac
/// (`Coordinateur.rafraichirApercu`), while listening or transcribing.
pub(crate) fn set_preview(app: &AppHandle, text: &str) {
    if !matches!(
        hud().phase,
        HudPhase::Listening { .. } | HudPhase::Transcribing
    ) {
        return;
    }
    let settings = crate::settings::get_settings(app);
    let preview = crate::managers::transcription::replace_text(text, &settings);
    change(app, |s| {
        if matches!(s.phase, HudPhase::Listening { .. } | HudPhase::Transcribing) {
            s.preview = (!preview.is_empty()).then_some(preview);
        }
    });
}

/// The microphone level (the loudest band of Handy's meter, 0 to 1) to the
/// HUD window only. Throttled by the caller (`overlay::emit_levels`).
pub(crate) fn emit_level(app: &AppHandle, levels: &[f32]) {
    let level = levels
        .iter()
        .copied()
        .fold(0.0_f32, f32::max)
        .clamp(0.0, 1.0);
    if let Err(e) = (HudLevel { level }).emit_to(app, "recording_overlay") {
        debug!("Failed to emit HudLevel: {e}");
    }
}

fn spawn_named(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(work) {
        warn!("Failed to start the {name} thread: {e}");
    }
}

// ---------------------------------------------------------------------------
// The dictation engine: can a press dictate now (the Mac's `EtatApp.Moteur`).

/// Where the transcription model stands, as the Dictations screen and the
/// panel say it (`VuePrincipale.libelle`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EngineStatus {
    /// No transcription model is selected, or its file is not on disk:
    /// nothing can be dictated.
    Missing,
    /// The model is loading into memory.
    Loading,
    /// A press dictates: the model is loaded, or loads at the first press.
    Ready,
    /// The model is transcribing (a dictation, or a file of the history).
    Busy,
    /// The last load failed, with Handy's reason; the next press tries
    /// again.
    Failed { message: String },
}

/// The engine's state, emitted to every window when it changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct EngineState {
    pub status: EngineStatus,
    /// Displayed name of the selected transcription model, if it is known.
    pub model_name: Option<String>,
}

/// The engine now, for a window that opens after the last `EngineState`.
#[tauri::command]
#[specta::specta]
pub fn get_engine_state(app: AppHandle) -> ApiResult<EngineState> {
    watch_engine(&app);
    let state = engine_state(&app);
    *last_engine() = Some(state.clone());
    Ok(state)
}

/// The last load, as Handy's `model-state-changed` events tell it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Load {
    Idle,
    Loading,
    Failed(String),
}

static LOAD: Mutex<Load> = Mutex::new(Load::Idle);
static LAST_ENGINE: Mutex<Option<EngineState>> = Mutex::new(None);

fn load() -> MutexGuard<'static, Load> {
    LOAD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn last_engine() -> MutexGuard<'static, Option<EngineState>> {
    LAST_ENGINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a `model-state-changed` event (`ModelStateEvent`) does to the load.
/// `None`: nothing (an event this does not know).
fn load_after(event_type: &str, error: Option<&str>) -> Option<Load> {
    match event_type {
        "loading_started" => Some(Load::Loading),
        "loading_failed" => Some(Load::Failed(
            error.unwrap_or("the model did not load").to_string(),
        )),
        "loading_completed" | "unloaded" | "selection_changed" => Some(Load::Idle),
        _ => None,
    }
}

/// Missing first (nothing else matters without a model), then a load under
/// way, then work, then the last failure.
fn status(present: bool, load: &Load, busy: bool) -> EngineStatus {
    match load {
        _ if !present => EngineStatus::Missing,
        Load::Loading => EngineStatus::Loading,
        _ if busy => EngineStatus::Busy,
        Load::Failed(message) => EngineStatus::Failed {
            message: message.clone(),
        },
        Load::Idle => EngineStatus::Ready,
    }
}

fn engine_state(app: &AppHandle) -> EngineState {
    use crate::managers::model::ModelManager;
    use crate::managers::transcription::TranscriptionManager;
    use std::sync::Arc;
    let selected = crate::settings::get_settings(app).selected_model;
    let models = app.try_state::<Arc<ModelManager>>();
    let present = !selected.is_empty()
        && models
            .as_ref()
            .is_some_and(|m| m.get_model_path(&selected).is_ok());
    let model_name = models
        .as_ref()
        .and_then(|m| m.get_model_info(&selected))
        .map(|info| info.name);
    let transcribing = matches!(hud().phase, HudPhase::Transcribing | HudPhase::Formatting);
    // ponytail: a history retry (`job_active`) is seen at the next HUD or
    // model event, not the moment it starts; give the job queue an event
    // if that shows.
    let job = app
        .try_state::<Arc<TranscriptionManager>>()
        .is_some_and(|t| t.job_active());
    let load = load().clone();
    EngineState {
        status: status(present, &load, transcribing || job),
        model_name,
    }
}

/// Emits `EngineState` when it changed since the last one sent.
fn refresh_engine(app: &AppHandle) {
    watch_engine(app);
    let state = engine_state(app);
    let mut last = last_engine();
    if last.as_ref() == Some(&state) {
        return;
    }
    if let Err(e) = state.clone().emit(app) {
        warn!("Failed to emit EngineState: {e}");
    }
    *last = Some(state);
}

/// Follows Handy's model events, once: loads, downloads, deletions and a
/// new selection change the engine's state. Started by the first
/// `get_engine_state` or HUD change.
pub(crate) fn watch_engine(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let listener = app.clone();
    app.listen("model-state-changed", move |event| {
        match serde_json::from_str::<serde_json::Value>(event.payload()) {
            Ok(payload) => {
                let kind = payload["event_type"].as_str().unwrap_or_default();
                if let Some(next) = load_after(kind, payload["error"].as_str()) {
                    *load() = next;
                }
            }
            Err(e) => warn!("Unreadable model-state-changed event: {e}"),
        }
        refresh_engine(&listener);
    });
    for name in ["model-download-complete", "model-deleted", "models-updated"] {
        let listener = app.clone();
        app.listen(name, move |_| refresh_engine(&listener));
    }
}

// ---------------------------------------------------------------------------
// The dictation under way: its mode and its app, read at key press.

/// What a dictation is for, read at key press as on the Mac
/// (`Coordinateur.recevoir`, `.appui`): the app in front, the mode it
/// resolves to, and the context when the mode asks for it.
#[derive(Clone, Debug, Default)]
pub(crate) struct DictationTarget {
    pub app: Option<AppRef>,
    pub mode: Option<Mode>,
    pub context: Option<DictationContext>,
}

static SESSION: Mutex<Option<DictationTarget>> = Mutex::new(None);

fn session() -> MutexGuard<'static, Option<DictationTarget>> {
    SESSION.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Key press: reads the app in front, resolves the mode (the one of a mode
/// shortcut just pressed first), reads the context if the mode wants it,
/// and shows the HUD listening. A failing `foreground_app` means no app, so
/// no mode by app.
pub(crate) fn begin(app: &AppHandle, settings: &AppSettings) {
    let foreground = match crate::platform::foreground_app() {
        Ok(found) => found,
        Err(e) => {
            debug!("No foreground app for the dictation's mode: {e}");
            None
        }
    };
    let list = modes::ModeList::of(settings);
    let forced = fresh(forced().take(), Instant::now())
        .and_then(|id| list.modes.iter().find(|m| modes::same_id(&m.id, &id)));
    let mode = forced
        .or_else(|| {
            modes::resolve(
                &list.modes,
                list.active.as_deref(),
                foreground.as_ref().map(|a| a.id.as_str()),
            )
        })
        .cloned();
    let context = mode
        .as_ref()
        .filter(|m| wants_context(m))
        .map(|_| read_context(app, foreground.as_ref()));
    // A mode's shortcut is a toggle (`Coordinateur.basculer`).
    let locked = forced.is_some() || settings.shortcut_activation == ShortcutActivation::Toggle;
    *session() = Some(DictationTarget {
        app: foreground,
        mode: mode.clone(),
        context,
    });
    change(app, |s| listening(s, mode.as_ref(), locked, now_ms()));
}

/// How long the mode of a pressed mode shortcut waits for the dictation the
/// press opens. Past it, the press is taken as refused (no model, no
/// microphone) and the next dictation resolves its mode as usual.
const FORCED_MODE_WINDOW: Duration = Duration::from_secs(2);

/// The mode of the mode shortcut just pressed (the Mac's `modeImpose`),
/// taken by the next `begin`.
struct Forced {
    id: String,
    at: Instant,
}

static FORCED: Mutex<Option<Forced>> = Mutex::new(None);

fn forced() -> MutexGuard<'static, Option<Forced>> {
    FORCED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The forced mode's id, unless it waited longer than `FORCED_MODE_WINDOW`.
fn fresh(forced: Option<Forced>, now: Instant) -> Option<String> {
    forced
        .filter(|f| now.saturating_duration_since(f.at) < FORCED_MODE_WINDOW)
        .map(|f| f.id)
}

/// What a press of a mode's shortcut does (`Coordinateur.basculer`).
#[derive(Debug, PartialEq, Eq)]
enum ModePress {
    /// Nothing under way: a dictation opens in that mode.
    Open,
    /// Listening: the dictation ends and pastes, whatever opened it.
    Close,
    /// The text is being finished or pasted: no effect.
    Ignore,
}

fn mode_press(phase: &HudPhase) -> ModePress {
    match phase {
        HudPhase::Hidden | HudPhase::Error { .. } => ModePress::Open,
        HudPhase::Listening { .. } => ModePress::Close,
        HudPhase::Transcribing | HudPhase::Formatting => ModePress::Ignore,
    }
}

/// A mode's own shortcut was pressed: the first press opens a dictation in
/// that mode, the next one pastes it, as the dictation key does in toggle
/// mode. Goes through the transcription coordinator as a press of the
/// dictation key.
pub(crate) fn mode_shortcut_pressed(app: &AppHandle, mode_id: &str, hotkey: &str) {
    let phase = hud().phase.clone();
    match mode_press(&phase) {
        ModePress::Ignore => {
            debug!("Mode shortcut {hotkey} ignored while the text is finished");
            return;
        }
        ModePress::Open => {
            *forced() = Some(Forced {
                id: mode_id.to_string(),
                at: Instant::now(),
            });
        }
        ModePress::Close => {}
    }
    let Some(coordinator) = app.try_state::<crate::TranscriptionCoordinator>() else {
        warn!("Mode shortcut {hotkey}: the transcription coordinator is not ready");
        return;
    };
    coordinator.send_input(
        "transcribe",
        hotkey,
        true,
        ShortcutActivation::Toggle,
        Duration::ZERO,
    );
}

/// `Coordinateur.lireContexte`: only for a mode that reworks the text and
/// asks for it, and always for the dictated instruction.
fn wants_context(mode: &Mode) -> bool {
    mode.processing != ModeProcessing::Raw
        && (mode.context || mode.processing == ModeProcessing::Instruction)
}

/// The app's name, the selected text and the clipboard. Without a selection
/// the instruction mode pastes the raw text, as the Mac does.
fn read_context(app: &AppHandle, foreground: Option<&AppRef>) -> DictationContext {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let clipboard = match app.clipboard().read_text() {
        Ok(text) => Some(text),
        Err(e) => {
            debug!("Clipboard not read for the mode's context: {e}");
            None
        }
    };
    // `PositionChamp.texteSelectionne`, read at the start of the dictation.
    let selection = match crate::platform::selected_text() {
        Ok(selection) => selection,
        Err(e) => {
            debug!("Selected text not read for the mode's context: {e}");
            None
        }
    };
    DictationContext {
        app: foreground.map(|a| a.name.clone()),
        selection,
        clipboard,
    }
}

/// Key up (or start failed): the dictation's target, which the rest of the
/// chain carries. `None` when no dictation was open.
pub(crate) fn end_listening() -> Option<DictationTarget> {
    session().take()
}

/// `next_mode` during a dictation (`Coordinateur.modeSuivantPendantDictee`):
/// changes this dictation's mode only, and lists the modes on the HUD for
/// `MODE_LIST_SECS`. `None` outside a dictation.
pub(crate) fn next_mode_in_dictation(app: &AppHandle) -> Option<Mode> {
    let mut session = session();
    let target = session.as_mut()?;
    let settings = crate::settings::get_settings(app);
    let list = modes::ModeList::of(&settings);
    let next = modes::next(&list.modes, target.mode.as_ref().map(|m| m.id.as_str()))?.clone();
    if wants_context(&next) && target.context.is_none() {
        target.context = Some(read_context(app, target.app.as_ref()));
    }
    target.mode = Some(next.clone());
    let generation = MODE_LIST_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let chip = chip(Some(&next));
    change(app, |s| {
        s.mode_name = chip;
        s.mode_id = Some(next.id.clone());
        s.mode_list = true;
    });
    drop(session);
    let app = app.clone();
    spawn_named("hud-modes", move || {
        std::thread::sleep(Duration::from_secs(MODE_LIST_SECS));
        if MODE_LIST_GENERATION.load(Ordering::SeqCst) == generation {
            change(&app, |s| s.mode_list = false);
        }
    });
    debug!("Mode of the dictation under way: {}", next.name);
    Some(next)
}

// ---------------------------------------------------------------------------
// After the transcription: replacements, then the mode (`Coordinateur.finaliser`).

/// The text of a dictation once shaped: after the replacements, and what to
/// paste with the alert of the mode, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shaped {
    pub replaced: String,
    pub applied: Applied,
}

/// Whether `mode` sends the text to the text model at all.
pub(crate) fn reworks(mode: Option<&Mode>) -> bool {
    mode.is_some_and(|m| m.processing != ModeProcessing::Raw)
}

/// The replacements on the recognized text, then the mode, within `budget`
/// (`Modes.appliquer`). `ask(instructions, text)` is the text model; its
/// failure, the budget going by or an answer left empty give the replaced
/// text back with an alert (`murmur_core::modes::accept`). `before_model`
/// runs once the mode is known to rework a text (the HUD's formatting
/// state). Blocks up to `budget`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn shape(
    recognized: &str,
    settings: &AppSettings,
    mode: Option<&Mode>,
    language: &str,
    context: Option<&DictationContext>,
    budget: Duration,
    before_model: impl FnOnce(),
    ask: impl FnOnce(String, String) -> ApiResult<String> + Send + 'static,
) -> Shaped {
    let replaced = crate::managers::transcription::replace_text(recognized, settings);
    let applied = match mode.filter(|m| reworks(Some(m))) {
        Some(mode) if !replaced.is_empty() => {
            before_model();
            let limit = modes::text_limit(settings.murmur.text_model.source);
            apply_mode(
                &modes::to_core(mode),
                &replaced,
                language,
                context,
                limit,
                budget,
                ask,
            )
        }
        _ => Applied {
            text: replaced.clone(),
            alert: None,
        },
    };
    Shaped { replaced, applied }
}

/// `prepare`, the model on a thread of its own for at most `budget`, then
/// `accept`. A model still running at the deadline is left to finish on its
/// thread; its answer is dropped.
// ponytail: the request is not cancelled at the deadline; the local server
// stays busy until it answers. Cancel through `text_model` if that shows.
pub(crate) fn apply_mode(
    mode: &core::Mode,
    text: &str,
    language: &str,
    context: Option<&DictationContext>,
    limit: usize,
    budget: Duration,
    ask: impl FnOnce(String, String) -> ApiResult<String> + Send + 'static,
) -> Applied {
    let request = match core::prepare(mode, text, language, context, limit) {
        Prepared::Done(applied) => return applied,
        Prepared::Ask(request) => request,
    };
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("mode".into())
        .spawn(move || {
            let _ = tx.send(ask(request.instructions, request.text));
        });
    if let Err(e) = spawned {
        let message = format!("text model thread not started: {e}");
        return core::accept(mode, text, Answer::Failed(&message));
    }
    match rx.recv_timeout(budget) {
        Ok(Ok(answer)) => core::accept(mode, text, Answer::Text(&answer)),
        Ok(Err(e)) => core::accept(mode, text, Answer::Failed(&e.message)),
        Err(RecvTimeoutError::Timeout) => core::accept(mode, text, Answer::TimedOut),
        Err(RecvTimeoutError::Disconnected) => core::accept(
            mode,
            text,
            Answer::Failed("the text model stopped without an answer"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::modes::default_modes;
    use crate::api::ApiError;
    use crate::settings::{get_default_settings, TextReplacement};

    fn mode(processing: ModeProcessing) -> Mode {
        Mode {
            processing,
            instructions: "Make it formal.".into(),
            ..default_modes()[1].clone()
        }
    }

    fn settings_with(from: &str, to: &str) -> AppSettings {
        let mut settings = get_default_settings();
        settings.text_replacements = vec![TextReplacement {
            from: from.into(),
            to: to.into(),
        }];
        settings
    }

    const BUDGET: Duration = Duration::from_millis(200);

    #[test]
    fn replacements_run_before_the_mode_sees_the_text() {
        let settings = settings_with("tomate", "Tomato");
        let shaped = shape(
            "une tomate rouge",
            &settings,
            Some(&mode(ModeProcessing::Message)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, text| {
                assert!(text.contains("Tomato"), "the model got {text:?}");
                Ok(format!("Answer: {text}"))
            },
        );
        assert_eq!(shaped.replaced, "une Tomato rouge");
        assert_eq!(shaped.applied.text, "Answer: une Tomato rouge");
        assert_eq!(shaped.applied.alert, None);
    }

    #[test]
    fn a_failing_model_pastes_the_replaced_text_with_an_alert() {
        let settings = settings_with("tomate", "Tomato");
        let shaped = shape(
            "une tomate",
            &settings,
            Some(&mode(ModeProcessing::Message)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, _| {
                Err(ApiError::new(
                    super::super::ApiErrorCode::NoTextModel,
                    "none",
                ))
            },
        );
        assert_eq!(shaped.applied.text, "une Tomato");
        assert!(shaped.applied.alert.is_some_and(|a| a.contains("none")));
    }

    #[test]
    fn a_model_past_the_budget_pastes_the_raw_text() {
        let started = std::time::Instant::now();
        let shaped = shape(
            "bonjour",
            &get_default_settings(),
            Some(&mode(ModeProcessing::Note)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, _| {
                std::thread::sleep(Duration::from_secs(2));
                Ok("too late".into())
            },
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(shaped.applied.text, "bonjour");
        assert!(shaped.applied.alert.is_some_and(|a| a.contains("dépassé")));
    }

    #[test]
    fn an_empty_answer_is_invalid() {
        let shaped = shape(
            "bonjour",
            &get_default_settings(),
            Some(&mode(ModeProcessing::Email)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, _| Ok("<think>hmm</think>  ".into()),
        );
        assert_eq!(shaped.applied.text, "bonjour");
        assert!(shaped.applied.alert.is_some());
    }

    #[test]
    fn a_raw_mode_never_calls_the_model() {
        let shaped = shape(
            "bonjour",
            &get_default_settings(),
            Some(&mode(ModeProcessing::Raw)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, _| panic!("raw text needs no model"),
        );
        assert_eq!(shaped.applied.text, "bonjour");
    }

    #[test]
    fn the_instruction_mode_without_a_selection_pastes_the_dictation() {
        let shaped = shape(
            "plus court",
            &get_default_settings(),
            Some(&mode(ModeProcessing::Instruction)),
            "fr",
            Some(&DictationContext::default()),
            BUDGET,
            || {},
            |_, _| panic!("no selection, no model"),
        );
        assert_eq!(shaped.applied.text, "plus court");
    }

    #[test]
    fn a_replacement_that_empties_the_text_skips_the_mode() {
        let shaped = shape(
            "euh",
            &settings_with("euh", ""),
            Some(&mode(ModeProcessing::Message)),
            "fr",
            None,
            BUDGET,
            || {},
            |_, _| panic!("nothing to rework"),
        );
        assert_eq!(shaped.applied.text, "");
    }

    #[test]
    fn listening_starts_a_fresh_hud_and_raw_modes_show_no_chip() {
        let mut state = HudState {
            phase: HudPhase::Error {
                message: "old".into(),
            },
            preview: Some("old".into()),
            audio_ms: Some(5),
            ..HudState::HIDDEN
        };
        let modes = default_modes();
        listening(&mut state, Some(&modes[0]), false, 42);
        assert_eq!(state.phase, HudPhase::Listening { locked: false });
        assert_eq!(state.mode_name, None);
        assert_eq!(state.mode_id.as_deref(), Some(modes[0].id.as_str()));
        assert_eq!(state.listening_since_ms, Some(42));
        assert_eq!((state.preview, state.audio_ms), (None, None));
        assert_eq!(chip(Some(&modes[1])).as_deref(), Some("Message"));
    }

    #[test]
    fn the_engine_says_missing_first_then_loading_busy_failed_ready() {
        let failed = Load::Failed("bad file".into());
        assert_eq!(status(false, &Load::Loading, true), EngineStatus::Missing);
        assert_eq!(status(true, &Load::Loading, true), EngineStatus::Loading);
        assert_eq!(status(true, &Load::Idle, true), EngineStatus::Busy);
        assert_eq!(status(true, &failed, true), EngineStatus::Busy);
        assert_eq!(
            status(true, &failed, false),
            EngineStatus::Failed {
                message: "bad file".into()
            }
        );
        assert_eq!(status(true, &Load::Idle, false), EngineStatus::Ready);
    }

    #[test]
    fn handy_model_events_move_the_load() {
        assert_eq!(load_after("loading_started", None), Some(Load::Loading));
        assert_eq!(
            load_after("loading_failed", Some("no memory")),
            Some(Load::Failed("no memory".into()))
        );
        assert!(matches!(
            load_after("loading_failed", None),
            Some(Load::Failed(_))
        ));
        for done in ["loading_completed", "unloaded", "selection_changed"] {
            assert_eq!(load_after(done, None), Some(Load::Idle), "{done}");
        }
        assert_eq!(load_after("something_new", None), None);
    }

    #[test]
    fn a_mode_shortcut_opens_closes_or_waits_as_on_the_mac() {
        assert_eq!(mode_press(&HudPhase::Hidden), ModePress::Open);
        let error = HudPhase::Error {
            message: "x".into(),
        };
        assert_eq!(mode_press(&error), ModePress::Open);
        let listening = HudPhase::Listening { locked: false };
        assert_eq!(mode_press(&listening), ModePress::Close);
        assert_eq!(mode_press(&HudPhase::Transcribing), ModePress::Ignore);
        assert_eq!(mode_press(&HudPhase::Formatting), ModePress::Ignore);
    }

    #[test]
    fn a_forced_mode_is_kept_for_the_dictation_it_opens_only() {
        let at = Instant::now();
        let forced = |id: &str| Some(Forced { id: id.into(), at });
        assert_eq!(fresh(forced("a"), at).as_deref(), Some("a"));
        assert_eq!(
            fresh(
                forced("a"),
                at + FORCED_MODE_WINDOW - Duration::from_millis(1)
            )
            .as_deref(),
            Some("a")
        );
        assert_eq!(fresh(forced("a"), at + FORCED_MODE_WINDOW), None);
        assert_eq!(fresh(None, at), None);
    }

    #[test]
    fn the_context_is_read_only_for_modes_that_use_it() {
        let mut m = mode(ModeProcessing::Message);
        assert!(!wants_context(&m));
        m.context = true;
        assert!(wants_context(&m));
        assert!(wants_context(&mode(ModeProcessing::Instruction)));
        m.processing = ModeProcessing::Raw;
        assert!(!wants_context(&m));
    }
}
