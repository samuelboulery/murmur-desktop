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

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use log::{debug, warn};
use murmur_core::modes::{self as core, Answer, Applied, DictationContext, Prepared};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;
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
        preview: None,
        mode_list: false,
        listening_since_ms: None,
        audio_ms: None,
    };
}

/// Applies `change` and, when the state moved, sends it to every window,
/// under the lock so that the last event is always the state.
fn change(app: &AppHandle, change: impl FnOnce(&mut HudState)) {
    let mut state = hud();
    let before = state.clone();
    change(&mut state);
    if *state != before {
        if let Err(e) = state.clone().emit(app) {
            warn!("Failed to emit HudState: {e}");
        }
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

fn listening(state: &mut HudState, mode_name: Option<String>, locked: bool, now_ms: i64) {
    *state = HudState {
        phase: HudPhase::Listening { locked },
        mode_name,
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

/// Key press: reads the app in front, resolves the mode, reads the context
/// if the mode wants it, and shows the HUD listening. A failing
/// `foreground_app` means no app, so no mode by app.
pub(crate) fn begin(app: &AppHandle, settings: &AppSettings) {
    let foreground = match crate::platform::foreground_app() {
        Ok(found) => found,
        Err(e) => {
            debug!("No foreground app for the dictation's mode: {e}");
            None
        }
    };
    let list = modes::ModeList::of(settings);
    let mode = modes::resolve(
        &list.modes,
        list.active.as_deref(),
        foreground.as_ref().map(|a| a.id.as_str()),
    )
    .cloned();
    let context = mode
        .as_ref()
        .filter(|m| wants_context(m))
        .map(|_| read_context(app, foreground.as_ref()));
    let chip = chip(mode.as_ref());
    let locked = settings.shortcut_activation == ShortcutActivation::Toggle;
    *session() = Some(DictationTarget {
        app: foreground,
        mode,
        context,
    });
    change(app, |s| listening(s, chip, locked, now_ms()));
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
        listening(&mut state, chip(Some(&modes[0])), false, 42);
        assert_eq!(state.phase, HudPhase::Listening { locked: false });
        assert_eq!(state.mode_name, None);
        assert_eq!(state.listening_since_ms, Some(42));
        assert_eq!((state.preview, state.audio_ms), (None, None));
        assert_eq!(chip(Some(&modes[1])).as_deref(), Some("Message"));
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
