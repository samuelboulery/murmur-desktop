// Filled by workstream D (dictation, modes, history, HUD).

//! Dictation modes: what the text model does with the recognized text, and
//! the apps that switch a mode on by themselves. Stored in
//! `KlythiSettings::modes` and `KlythiSettings::active_mode_id`; these
//! commands are the only way to change them.
//!
//! Resolution at key press, as on the Mac (`Modes.resoudre`): the mode whose
//! own shortcut was pressed, else the first mode whose `apps` holds the
//! foreground app, else the active mode, else the first of the list.
//!
//! Order of a dictation, as on the Mac (`Coordinateur.finaliser`): speech
//! model, filler words removed, replacements, then the mode's text model,
//! then the paste. The replacements run before the mode.
//!
//! The Mac stores SF Symbols and French tint names (`bleu`); klythi stores
//! the interface's own icon keys and English tint names (`blue`).

//! To retire once the Modes screen uses this file: Handy's post-processing
//! prompts, which modes replace (`shortcut::change_post_process_enabled_setting`,
//! `add_post_process_prompt`, `update_post_process_prompt`,
//! `delete_post_process_prompt`, `set_post_process_selected_prompt`). The
//! provider commands are to retire too: no screen reaches them since the
//! online text source was taken out.

use std::sync::{Mutex, PoisonError};

use klythi_core::modes as core;
use klythi_core::text_models::Engine;
use log::{error, warn};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;
use tauri_specta::Event;
use uuid::Uuid;

use super::settings::KlythiSettingsChanged;
use super::text_model::TextModelSource;
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::settings::{get_settings, write_settings, AppSettings};

/// At most this many modes.
pub const MAX_MODES: usize = 50;
/// Longest `Mode::instructions`, in characters.
pub const MAX_MODE_INSTRUCTIONS: usize = 2_000;
/// How long the text model may take before the raw text is pasted instead.
pub const MODE_BUDGET_SECS: u64 = 20;
/// Each piece of context (app, selection, clipboard) is cut to this many
/// characters. `ModeProcessing::Instruction` refuses a longer selection.
pub const CONTEXT_CHARS: usize = 2_000;

/// What the text model does with the recognized text, after the replacements
/// and before the paste. The Mac's `Traitement` (`brut`, `nettoyage`,
/// `message`, `courriel`, `note`, `personnalise`, `consigne`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModeProcessing {
    /// Pasted as recognized. The only one that needs no text model.
    #[default]
    Raw,
    /// Punctuation and capitals, hesitations removed, words kept.
    Cleanup,
    /// A message ready to send.
    Message,
    /// An email: greeting, body, closing.
    Email,
    /// A note: bullets, decisions and actions.
    Note,
    /// The user's own instructions (`Mode::instructions`), which may not be
    /// empty.
    Custom,
    /// The dictation is an instruction applied to the selected text, which it
    /// replaces. Without a selection: raw text. On a failure nothing is
    /// pasted and the selection stays.
    Instruction,
}

/// One dictation mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Mode {
    /// A UUID. The four shipped modes keep fixed ids (`default_modes`).
    pub id: String,
    pub name: String,
    /// Icon key, one of the interface's icon set (`mic`, `message`, `mail`,
    /// `note`, ...). Unknown keys show the default icon.
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Tint name of the design tokens (`gray`, `blue`, `indigo`, `orange`,
    /// ...).
    #[serde(default = "default_tint")]
    pub tint: String,
    #[serde(default)]
    pub processing: ModeProcessing,
    /// Read only by `ModeProcessing::Custom`.
    #[serde(default)]
    pub instructions: String,
    /// Apps that switch this mode on: `AppRef::id` values (the executable
    /// name on Windows, lowercase, such as `outlook.exe`; the bundle id on
    /// macOS).
    #[serde(default)]
    pub apps: Vec<String>,
    /// Gives the model the foreground app's name, the selected text and the
    /// clipboard, each cut to `CONTEXT_CHARS`. No effect on `Raw`.
    #[serde(default)]
    pub context: bool,
    /// Global shortcut that starts a dictation in this mode (first press) and
    /// pastes it (second press), in the format of Handy's bindings
    /// (`ctrl+alt+m`). `None`: no shortcut.
    #[serde(default)]
    pub shortcut: Option<String>,
}

fn default_icon() -> String {
    "mic".to_string()
}

fn default_tint() -> String {
    "blue".to_string()
}

/// The modes of a first launch, with the Mac's fixed ids: the active mode a
/// user saved stays valid after an update. The first one pastes exactly what
/// was recognized.
pub fn default_modes() -> Vec<Mode> {
    let mode = |n: u8, name: &str, icon: &str, tint: &str, processing| Mode {
        id: format!("0000000{n}-0000-4000-8000-000000000000"),
        name: name.to_string(),
        icon: icon.to_string(),
        tint: tint.to_string(),
        processing,
        instructions: String::new(),
        apps: Vec::new(),
        context: false,
        shortcut: None,
    };
    vec![
        mode(1, "Voix brute", "mic", "gray", ModeProcessing::Raw),
        mode(2, "Message", "message", "blue", ModeProcessing::Message),
        mode(3, "Courriel", "mail", "indigo", ModeProcessing::Email),
        mode(4, "Note", "note", "orange", ModeProcessing::Note),
    ]
}

/// A mode to create: everything but its id.
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct ModeDraft {
    pub name: String,
    pub icon: String,
    pub tint: String,
    pub processing: ModeProcessing,
    pub instructions: String,
    pub apps: Vec<String>,
    pub context: bool,
    pub shortcut: Option<String>,
}

/// The modes in their order, and the one chosen by hand.
#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub struct ModesChanged {
    pub modes: Vec<Mode>,
    /// `None`: the first of the list.
    pub active_id: Option<String>,
}

/// An app a mode can be tied to, or that a meeting is detected in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AppRef {
    /// Stable identifier: the executable name on Windows, lowercase
    /// (`teams.exe`); the bundle id on macOS.
    pub id: String,
    /// Displayed name ("Microsoft Teams").
    pub name: String,
}

/// The modes and the active one.
#[tauri::command]
#[specta::specta]
pub fn list_modes(app: AppHandle) -> ApiResult<ModesChanged> {
    let settings = get_settings(&app);
    let list = ModeList::of(&settings);
    Ok(ModesChanged {
        modes: list.modes,
        active_id: list.active,
    })
}

/// Adds a mode at the end of the list. `InvalidInput`: empty name, more than
/// `MAX_MODES`, instructions empty for `Custom` or longer than
/// `MAX_MODE_INSTRUCTIONS`, a shortcut already taken. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn create_mode(app: AppHandle, draft: ModeDraft) -> ApiResult<Mode> {
    edit(&app, |list| {
        Ok(list.create(draft, Uuid::new_v4().to_string()))
    })
}

/// Replaces the mode of the same id. `NotFound`, or `InvalidInput` as for
/// `create_mode`. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn update_mode(app: AppHandle, mode: Mode) -> ApiResult<Mode> {
    edit(&app, |list| list.update(mode))
}

/// Removes a mode. The last one cannot be removed (`InvalidInput`). When it
/// was the active one, the first of the list becomes active. Emits
/// `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn delete_mode(app: AppHandle, id: String) -> ApiResult<()> {
    edit(&app, |list| list.delete(&id))
}

/// Puts the modes in the order of `ids`, which must hold every id once
/// (`InvalidInput` otherwise). Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn reorder_modes(app: AppHandle, ids: Vec<String>) -> ApiResult<()> {
    edit(&app, |list| list.reorder(&ids))
}

/// Chooses the mode used when no app claims one. Emits `ModesChanged`.
#[tauri::command]
#[specta::specta]
pub fn set_active_mode(app: AppHandle, id: String) -> ApiResult<()> {
    edit(&app, |list| list.set_active(&id))
}

/// Moves to the next mode of the list, wrapping around, and returns it. What
/// the `DictationSettings::next_mode_shortcut` does. Outside a dictation it
/// changes and saves the active mode (emits `ModesChanged`); during one it
/// changes only that dictation's mode and the HUD lists the modes
/// (`HudState::mode_list`).
#[tauri::command]
#[specta::specta]
pub fn next_mode(app: AppHandle) -> ApiResult<Mode> {
    // `Coordinateur.modeSuivantPendantDictee`: during a dictation, only it.
    if let Some(mode) = super::dictation::next_mode_in_dictation(&app) {
        return Ok(mode);
    }
    edit(&app, |list| list.next())
}

/// The next-mode shortcut: `next_mode`, with its error logged (nobody waits
/// for an answer).
pub(crate) fn next_mode_from_shortcut(app: &AppHandle) {
    if let Err(e) = next_mode(app.clone()) {
        error!("Next mode shortcut: {e}");
    }
}

/// The apps with a window right now, for the app picker of a mode and of the
/// meeting detection rules. `Unsupported` on macOS for now.
#[tauri::command]
#[specta::specta]
pub fn list_running_apps() -> ApiResult<Vec<AppRef>> {
    crate::platform::running_apps()
}

/// The modes and the active id as stored, with the shipped modes when the
/// list is empty (a store from before the modes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModeList {
    pub modes: Vec<Mode>,
    pub active: Option<String>,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

fn not_found(id: &str) -> ApiError {
    ApiError::new(ApiErrorCode::NotFound, format!("no mode has the id {id}"))
}

impl ModeList {
    pub fn of(settings: &AppSettings) -> Self {
        let klythi = &settings.klythi;
        if klythi.modes.is_empty() {
            return Self {
                modes: default_modes(),
                active: None,
            };
        }
        Self {
            modes: klythi.modes.clone(),
            active: klythi.active_mode_id.clone(),
        }
    }

    fn position(&self, id: &str) -> ApiResult<usize> {
        self.modes
            .iter()
            .position(|m| same_id(&m.id, id))
            .ok_or_else(|| not_found(id))
    }

    fn create(&mut self, draft: ModeDraft, id: String) -> Mode {
        let mode = normalized(Mode {
            id,
            name: draft.name,
            icon: draft.icon,
            tint: draft.tint,
            processing: draft.processing,
            instructions: draft.instructions,
            apps: draft.apps,
            context: draft.context,
            shortcut: draft.shortcut,
        });
        self.modes.push(mode.clone());
        mode
    }

    fn update(&mut self, mode: Mode) -> ApiResult<Mode> {
        let i = self.position(&mode.id)?;
        let mode = normalized(Mode {
            id: self.modes[i].id.clone(),
            ..mode
        });
        self.modes[i] = mode.clone();
        Ok(mode)
    }

    fn delete(&mut self, id: &str) -> ApiResult<()> {
        let i = self.position(id)?;
        if self.modes.len() == 1 {
            return Err(invalid("the last mode cannot be deleted"));
        }
        let removed = self.modes.remove(i);
        if self
            .active
            .as_deref()
            .is_some_and(|a| same_id(a, &removed.id))
        {
            self.active = None;
        }
        Ok(())
    }

    fn reorder(&mut self, ids: &[String]) -> ApiResult<()> {
        if ids.len() != self.modes.len() {
            return Err(invalid(format!(
                "{} ids for {} modes",
                ids.len(),
                self.modes.len()
            )));
        }
        let mut rest = self.modes.clone();
        let mut ordered = Vec::with_capacity(rest.len());
        for id in ids {
            let i = rest
                .iter()
                .position(|m| same_id(&m.id, id))
                .ok_or_else(|| invalid(format!("the id {id} is unknown or given twice")))?;
            ordered.push(rest.remove(i));
        }
        self.modes = ordered;
        Ok(())
    }

    fn set_active(&mut self, id: &str) -> ApiResult<()> {
        let i = self.position(id)?;
        self.active = Some(self.modes[i].id.clone());
        Ok(())
    }

    /// `Modes.suivant` on the active mode, which becomes the active one.
    fn next(&mut self) -> ApiResult<Mode> {
        let next = next(&self.modes, self.active.as_deref())
            .cloned()
            .ok_or_else(|| invalid("there is no mode"))?;
        self.active = Some(next.id.clone());
        Ok(next)
    }

    /// Why the list cannot be saved (`Reglages.valider` through
    /// `klythi_core::modes::list_fault`), plus the shortcuts: each one once,
    /// and none of `taken` (the other global shortcuts).
    pub fn check(&self, taken: &[String]) -> ApiResult<()> {
        if self.modes.is_empty() {
            return Err(invalid("at least one mode is needed"));
        }
        if let Some(mode) = self.modes.iter().find(|m| parse_id(&m.id).is_none()) {
            return Err(invalid(format!("the id of {} is not a UUID", mode.name)));
        }
        let active = match self.active.as_deref() {
            None => None,
            Some(id) => Some(parse_id(id).ok_or_else(|| invalid("the active id is not a UUID"))?),
        };
        if let Some(fault) = core::list_fault(&core_modes(&self.modes), active) {
            return Err(invalid(fault));
        }
        let mut seen: Vec<String> = taken.iter().map(|s| shortcut_key(s)).collect();
        for mode in &self.modes {
            let Some(shortcut) = mode.shortcut.as_deref() else {
                continue;
            };
            let key = shortcut_key(shortcut);
            if seen.contains(&key) {
                return Err(invalid(format!(
                    "the shortcut {shortcut} of {} is already taken",
                    mode.name
                )));
            }
            seen.push(key);
        }
        Ok(())
    }
}

/// Reads, changes, checks and saves the modes, then tells every window.
/// Nothing is saved when `change` or the check fails.
fn edit<T>(app: &AppHandle, change: impl FnOnce(&mut ModeList) -> ApiResult<T>) -> ApiResult<T> {
    // ponytail: one lock for the read-modify-write of the modes; the other
    // writers of the settings store are not under it.
    static WRITE: Mutex<()> = Mutex::new(());
    let _guard = WRITE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = get_settings(app);
    let before = ModeList::of(&settings);
    let mut list = before.clone();
    let result = change(&mut list)?;
    list.check(&taken_shortcuts(&settings))?;
    check_new_shortcuts(&before, &list, |keys| {
        crate::shortcut::validate_shortcut_for_implementation(
            keys,
            settings.keyboard_implementation,
        )
    })?;
    settings.klythi.modes = list.modes.clone();
    settings.klythi.active_mode_id = list.active.clone();
    let klythi = settings.klythi.clone();
    write_settings(app, settings);
    if let Err(e) = (ModesChanged {
        modes: list.modes,
        active_id: list.active,
    })
    .emit(app)
    {
        warn!("Failed to emit ModesChanged: {e}");
    }
    if let Err(e) = (KlythiSettingsChanged { settings: klythi }).emit(app) {
        warn!("Failed to emit KlythiSettingsChanged: {e}");
    }
    crate::shortcut::sync_klythi_shortcuts(app);
    Ok(result)
}

/// Each mode shortcut that is new or changed must be one the keyboard
/// backend can register (`valid`); the ones already saved are left alone,
/// so that a setting changed since does not lock every edit.
fn check_new_shortcuts(
    before: &ModeList,
    after: &ModeList,
    valid: impl Fn(&str) -> Result<(), String>,
) -> ApiResult<()> {
    for mode in &after.modes {
        let Some(keys) = mode.shortcut.as_deref() else {
            continue;
        };
        let kept = before
            .modes
            .iter()
            .any(|m| same_id(&m.id, &mode.id) && m.shortcut.as_deref() == Some(keys));
        if kept {
            continue;
        }
        valid(keys).map_err(|e| {
            invalid(format!(
                "the shortcut {keys} of {} cannot be used: {e}",
                mode.name
            ))
        })?;
    }
    Ok(())
}

/// The global shortcuts a mode may not take: Handy's bindings, the
/// next-mode shortcut and the meeting ones.
fn taken_shortcuts(settings: &AppSettings) -> Vec<String> {
    let klythi = &settings.klythi;
    settings
        .bindings
        .values()
        .map(|b| b.current_binding.clone())
        .chain(klythi.dictation.next_mode_shortcut.clone())
        .chain(klythi.meeting.marker_shortcut.clone())
        .chain(klythi.meeting.notebook_shortcut.clone())
        .filter(|s| !s.trim().is_empty())
        .collect()
}

/// A shortcut compared without case, spaces, modifier order or modifier
/// spelling (`option` is `alt`, `control` is `ctrl`, `cmd` is `super`), as
/// the keyboard backends read them.
pub(crate) fn shortcut_key(shortcut: &str) -> String {
    let mut parts: Vec<String> = shortcut
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .map(|p| match p.as_str() {
            "option" => "alt".to_string(),
            "control" => "ctrl".to_string(),
            "cmd" | "command" | "meta" | "win" | "windows" => "super".to_string(),
            _ => p,
        })
        .collect();
    parts.sort();
    parts.join("+")
}

/// Apps trimmed and lowercased (`AppRef::id` is lowercase on Windows), a
/// blank shortcut as none.
fn normalized(mut mode: Mode) -> Mode {
    mode.apps = mode.apps.iter().map(|a| a.trim().to_lowercase()).collect();
    mode.shortcut = mode
        .shortcut
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    mode
}

fn parse_id(id: &str) -> Option<Uuid> {
    Uuid::parse_str(id.trim()).ok()
}

/// Ids compare as UUIDs (the Mac writes them in uppercase), or as text when
/// one does not parse.
pub(crate) fn same_id(a: &str, b: &str) -> bool {
    match (parse_id(a), parse_id(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

impl From<ModeProcessing> for core::Processing {
    fn from(processing: ModeProcessing) -> Self {
        match processing {
            ModeProcessing::Raw => core::Processing::Raw,
            ModeProcessing::Cleanup => core::Processing::Cleanup,
            ModeProcessing::Message => core::Processing::Message,
            ModeProcessing::Email => core::Processing::Email,
            ModeProcessing::Note => core::Processing::Note,
            ModeProcessing::Custom => core::Processing::Custom,
            ModeProcessing::Instruction => core::Processing::Instruction,
        }
    }
}

/// The mode as `klythi_core` reads it. An id that is not a UUID becomes the
/// nil UUID (`check` refuses it before any save). The shortcut stays out:
/// the core's is a macOS key code.
pub(crate) fn to_core(mode: &Mode) -> core::Mode {
    core::Mode {
        id: parse_id(&mode.id).unwrap_or_else(Uuid::nil),
        name: mode.name.clone(),
        symbol: mode.icon.clone(),
        tint: mode.tint.clone(),
        processing: mode.processing.into(),
        instructions: mode.instructions.clone(),
        applications: mode.apps.clone(),
        sites: Vec::new(),
        context: mode.context,
        shortcut: None,
    }
}

fn core_modes(modes: &[Mode]) -> Vec<core::Mode> {
    modes.iter().map(to_core).collect()
}

fn active_uuid(active: Option<&str>) -> Option<Uuid> {
    active.and_then(parse_id)
}

/// The mode of a dictation (`Modes.resoudre`): the first mode whose `apps`
/// holds `app`, else the active one, else the first. `None` only for an
/// empty list. The mode of a pressed mode shortcut is the caller's.
pub(crate) fn resolve<'a>(
    modes: &'a [Mode],
    active: Option<&str>,
    app: Option<&str>,
) -> Option<&'a Mode> {
    let app = app.map(|a| a.trim().to_lowercase());
    let core = core_modes(modes);
    let found = core::resolve(&core, active_uuid(active), app.as_deref())?;
    modes.get(core.iter().position(|m| std::ptr::eq(m, found))?)
}

/// The mode after `current` (`Modes.suivant`), wrapping; the first without a
/// known `current`.
pub(crate) fn next<'a>(modes: &'a [Mode], current: Option<&str>) -> Option<&'a Mode> {
    let core = core_modes(modes);
    let found = core::next(&core, active_uuid(current))?;
    modes.get(core.iter().position(|m| std::ptr::eq(m, found))?)
}

/// Characters the chosen text model reads at once (`Engine::limit`).
pub(crate) fn text_limit(source: TextModelSource) -> usize {
    match source {
        TextModelSource::Local => Engine::Local.limit(),
        TextModelSource::Ollama => Engine::Ollama.limit(),
        TextModelSource::Apple => Engine::Apple.limit(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_saved_without_its_newer_fields_still_reads() {
        let mode: Mode = serde_json::from_str(r#"{"id":"x","name":"Old"}"#).unwrap();
        assert_eq!(mode.processing, ModeProcessing::Raw);
        assert_eq!(mode.icon, "mic");
        assert!(mode.apps.is_empty() && mode.shortcut.is_none());
    }

    fn list() -> ModeList {
        ModeList {
            modes: default_modes(),
            active: None,
        }
    }

    fn draft(name: &str) -> ModeDraft {
        ModeDraft {
            name: name.into(),
            icon: "mic".into(),
            tint: "blue".into(),
            processing: ModeProcessing::Cleanup,
            instructions: String::new(),
            apps: vec![" Outlook.EXE ".into()],
            context: false,
            shortcut: Some(" ".into()),
        }
    }

    fn code(result: ApiResult<()>) -> Option<ApiErrorCode> {
        result.err().map(|e| e.code)
    }

    #[test]
    fn a_created_mode_is_normalized_and_appended() {
        let mut modes = list();
        let id = Uuid::new_v4().to_string();
        let mode = modes.create(draft("Formel"), id.clone());
        assert_eq!(mode.apps, vec!["outlook.exe"]);
        assert_eq!(mode.shortcut, None);
        assert_eq!(modes.modes.last().map(|m| m.id.as_str()), Some(id.as_str()));
        assert!(modes.check(&[]).is_ok());
    }

    #[test]
    fn modes_are_checked_as_they_are_entered() {
        let refused = |change: fn(&mut ModeDraft)| {
            let mut modes = list();
            let mut d = draft("Formel");
            change(&mut d);
            modes.create(d, Uuid::new_v4().to_string());
            code(modes.check(&["ctrl+space".into()]))
        };
        let invalid = Some(ApiErrorCode::InvalidInput);
        assert_eq!(refused(|d| d.name = "  ".into()), invalid);
        assert_eq!(refused(|d| d.processing = ModeProcessing::Custom), invalid);
        assert_eq!(
            refused(|d| d.instructions = "x".repeat(MAX_MODE_INSTRUCTIONS + 1)),
            invalid
        );
        assert_eq!(refused(|d| d.apps.push("outlook.exe".into())), invalid);
        assert_eq!(refused(|d| d.shortcut = Some("Space+Ctrl".into())), invalid);
        assert_eq!(refused(|d| d.processing = ModeProcessing::Note), None);

        let mut full = list();
        for n in 0..MAX_MODES {
            full.create(draft(&format!("m{n}")), Uuid::new_v4().to_string());
            full.modes.last_mut().unwrap().apps.clear();
        }
        assert_eq!(code(full.check(&[])), invalid);
    }

    #[test]
    fn a_shortcut_taken_under_another_spelling_is_refused() {
        let mut modes = list();
        modes.modes[1].shortcut = Some("Option+M".into());
        assert_eq!(
            code(modes.check(&["alt+m".into()])),
            Some(ApiErrorCode::InvalidInput)
        );
        modes.modes[1].shortcut = Some("cmd+shift+1".into());
        modes.modes[2].shortcut = Some("shift+super+1".into());
        let e = modes.check(&[]).unwrap_err();
        assert!(e.message.contains("Courriel"), "{}", e.message);
    }

    #[test]
    fn only_new_shortcuts_are_checked_against_the_keyboard_backend() {
        let mut before = list();
        before.modes[1].shortcut = Some("old+bad".into());
        let refuse_bad = |keys: &str| {
            if keys.contains("bad") {
                Err("not a key".to_string())
            } else {
                Ok(())
            }
        };
        let mut after = before.clone();
        assert!(check_new_shortcuts(&before, &after, refuse_bad).is_ok());
        after.modes[2].shortcut = Some("new+bad".into());
        let e = check_new_shortcuts(&before, &after, refuse_bad).unwrap_err();
        assert_eq!(e.code, ApiErrorCode::InvalidInput);
        assert!(e.message.contains("Courriel") && e.message.contains("not a key"));
        after.modes[2].shortcut = Some("ctrl+alt+3".into());
        assert!(check_new_shortcuts(&before, &after, refuse_bad).is_ok());
    }

    #[test]
    fn two_modes_cannot_claim_one_app() {
        let mut modes = list();
        modes.create(draft("A"), Uuid::new_v4().to_string());
        modes.create(draft("B"), Uuid::new_v4().to_string());
        assert_eq!(code(modes.check(&[])), Some(ApiErrorCode::InvalidInput));
    }

    #[test]
    fn the_last_mode_stays_and_a_deleted_active_falls_back_to_the_first() {
        let mut modes = list();
        let third = modes.modes[2].id.clone();
        modes.set_active(&third).unwrap();
        modes.delete(&third).unwrap();
        assert_eq!(modes.active, None);
        assert_eq!(code(modes.delete("nope")), Some(ApiErrorCode::NotFound));
        while modes.modes.len() > 1 {
            let id = modes.modes[0].id.clone();
            modes.delete(&id).unwrap();
        }
        let id = modes.modes[0].id.clone();
        assert_eq!(code(modes.delete(&id)), Some(ApiErrorCode::InvalidInput));
    }

    #[test]
    fn reordering_needs_every_id_once() {
        let mut modes = list();
        let mut ids: Vec<String> = modes.modes.iter().map(|m| m.id.clone()).collect();
        ids.reverse();
        modes.reorder(&ids).unwrap();
        assert_eq!(modes.modes[0].name, "Note");
        let twice = vec![ids[0].clone(); ids.len()];
        assert_eq!(
            code(modes.reorder(&twice)),
            Some(ApiErrorCode::InvalidInput)
        );
        assert_eq!(
            code(modes.reorder(&ids[1..])),
            Some(ApiErrorCode::InvalidInput)
        );
        // An uppercase id, as the Mac writes them, is the same mode.
        modes.set_active(&ids[1].to_uppercase()).unwrap();
        assert_eq!(modes.active.as_deref(), Some(ids[1].as_str()));
    }

    #[test]
    fn next_wraps_and_becomes_the_active_mode() {
        let mut modes = list();
        // No active mode: the first, as `Modes.suivant` does.
        assert_eq!(modes.next().unwrap().name, "Voix brute");
        assert_eq!(modes.next().unwrap().name, "Message");
        let last = modes.modes[3].id.clone();
        modes.set_active(&last).unwrap();
        assert_eq!(modes.next().unwrap().name, "Voix brute");
    }

    #[test]
    fn a_mode_by_app_wins_over_the_active_one() {
        let mut modes = default_modes();
        modes[2].apps = vec!["outlook.exe".into()];
        let active = Some(modes[1].id.as_str());
        assert_eq!(
            resolve(&modes, active, Some("OUTLOOK.EXE")).unwrap().name,
            "Courriel"
        );
        assert_eq!(
            resolve(&modes, active, Some("notepad.exe")).unwrap().name,
            "Message"
        );
        assert_eq!(resolve(&modes, None, None).unwrap().name, "Voix brute");
        assert_eq!(next(&modes, active).unwrap().name, "Courriel");
    }

    #[test]
    fn the_shipped_modes_keep_the_ids_of_the_mac() {
        let modes = default_modes();
        assert_eq!(modes.len(), 4);
        assert_eq!(modes[0].id, "00000001-0000-4000-8000-000000000000");
        assert_eq!(modes[0].processing, ModeProcessing::Raw);
    }
}
