//! murmur's own global shortcuts, beside Handy's bindings: the next mode,
//! one per mode that has one, and the meeting's marker and notebook while a
//! meeting records. They are not in `AppSettings::bindings`: the table to
//! register is worked out from the murmur settings each time
//! (`sync_murmur_shortcuts`), and only the difference with what is
//! registered is applied.
//!
//! As on the Mac (`VueApp.swift`, `configurerRaccourcisModes`,
//! `configurerRaccourcisPastille`): a mode's shortcut is removed as soon as
//! the mode has none; the marker and notebook shortcuts are set while a
//! meeting records only, and give their keys back to the other apps
//! otherwise; everything is first removed, then set, so that two shortcuts
//! swapping keys do not run into each other.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use log::{debug, error, warn};
use tauri::{AppHandle, Manager};

use crate::meetings::MeetingManager;
use crate::settings::{get_settings, AppSettings, ShortcutBinding};

/// Binding id of `DictationSettings::next_mode_shortcut`.
pub const NEXT_MODE_BINDING: &str = "next_mode";
/// Binding ids of the modes: this prefix, then the mode's id.
pub const MODE_BINDING_PREFIX: &str = "mode:";
/// `MeetingSettings::marker_shortcut`, while a meeting records.
pub const MARKER_BINDING: &str = "meeting_marker";
/// `MeetingSettings::notebook_shortcut`, while a meeting records.
pub const NOTEBOOK_BINDING: &str = "meeting_notebook";

/// How often the meeting recording is looked at, to set or remove the
/// marker and notebook shortcuts (the pastille's watch, `WATCH_TICK` of
/// `api::recording`, runs at the same pace).
const RECORDING_POLL: Duration = Duration::from_millis(250);

/// Binding id to keys.
type Table = BTreeMap<String, String>;

struct Registry {
    /// What is registered with the keyboard backend now.
    registered: Table,
    /// `suspend_all_bindings`: nothing of murmur is registered until
    /// `resume_all_bindings`.
    suspended: bool,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    registered: BTreeMap::new(),
    suspended: false,
});

/// The shortcuts murmur wants from `settings`: the meeting ones only while
/// `recording`. A blank shortcut is none.
fn wanted(settings: &AppSettings, recording: bool) -> Table {
    let murmur = &settings.murmur;
    let mut table = Table::new();
    let mut put = |id: String, keys: Option<&String>| {
        if let Some(keys) = keys.map(|k| k.trim()).filter(|k| !k.is_empty()) {
            table.insert(id, keys.to_string());
        }
    };
    put(
        NEXT_MODE_BINDING.to_string(),
        murmur.dictation.next_mode_shortcut.as_ref(),
    );
    for mode in &crate::api::modes::ModeList::of(settings).modes {
        put(
            format!("{MODE_BINDING_PREFIX}{}", mode.id),
            mode.shortcut.as_ref(),
        );
    }
    if recording {
        put(
            MARKER_BINDING.to_string(),
            murmur.meeting.marker_shortcut.as_ref(),
        );
        put(
            NOTEBOOK_BINDING.to_string(),
            murmur.meeting.notebook_shortcut.as_ref(),
        );
    }
    table
}

/// Brings `registered` to `wanted`: every shortcut that goes or changes is
/// removed first, then every new one is set. A removal that fails is logged
/// and forgotten (nothing more can be done for it); a registration that
/// fails is logged and tried again at the next sync.
fn apply(
    registered: &mut Table,
    wanted: &Table,
    mut register: impl FnMut(&str, &str) -> Result<(), String>,
    mut unregister: impl FnMut(&str, &str) -> Result<(), String>,
) {
    let gone: Vec<(String, String)> = registered
        .iter()
        .filter(|(id, keys)| wanted.get(*id) != Some(*keys))
        .map(|(id, keys)| (id.clone(), keys.clone()))
        .collect();
    for (id, keys) in gone {
        if let Err(e) = unregister(&id, &keys) {
            error!("Failed to unregister the murmur shortcut {id} ({keys}): {e}");
        }
        registered.remove(&id);
    }
    for (id, keys) in wanted {
        if registered.contains_key(id) {
            continue;
        }
        match register(id, keys) {
            Ok(()) => {
                registered.insert(id.clone(), keys.clone());
            }
            Err(e) => error!("Failed to register the murmur shortcut {id} ({keys}): {e}"),
        }
    }
}

fn binding(id: &str, keys: &str) -> ShortcutBinding {
    ShortcutBinding {
        id: id.to_string(),
        name: id.to_string(),
        description: "murmur shortcut".to_string(),
        default_binding: String::new(),
        current_binding: keys.to_string(),
    }
}

fn meeting_recording(app: &AppHandle) -> bool {
    app.try_state::<Arc<MeetingManager>>()
        .is_some_and(|m| m.is_recording())
}

/// Sets, moves or removes murmur's shortcuts after the settings, the modes
/// or the meeting recording changed. Does nothing when all is in place.
pub fn sync_murmur_shortcuts(app: &AppHandle) {
    let settings = get_settings(app);
    let recording = meeting_recording(app);
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    let wanted = if registry.suspended {
        Table::new()
    } else {
        wanted(&settings, recording)
    };
    apply(
        &mut registry.registered,
        &wanted,
        |id, keys| super::register_shortcut(app, binding(id, keys)),
        |id, keys| super::unregister_shortcut(app, binding(id, keys)),
    );
}

/// `suspend_all_bindings` (true) and `resume_all_bindings` (false): while
/// the user records a shortcut, none of murmur's fires either.
pub(super) fn set_suspended(app: &AppHandle, suspended: bool) {
    REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .suspended = suspended;
    sync_murmur_shortcuts(app);
}

/// Before the keyboard implementation changes: removes murmur's shortcuts
/// from the current one, so that the next sync sets them in the new one.
pub(super) fn unregister_all(app: &AppHandle) {
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    apply(
        &mut registry.registered,
        &Table::new(),
        |_, _| Ok(()),
        |id, keys| super::unregister_shortcut(app, binding(id, keys)),
    );
}

/// Starts, once, the loop that follows the meeting recording: the marker
/// and notebook shortcuts are set when one starts and removed when it ends,
/// however it ends (the stop button, the call that hangs up, a start that
/// fails).
pub(super) fn watch_meeting_recording(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("meeting-shortcuts".into())
        .spawn(move || {
            let mut was = false;
            loop {
                let now = meeting_recording(&app);
                if now != was {
                    debug!("Meeting recording {now}: syncing the meeting shortcuts");
                    sync_murmur_shortcuts(&app);
                    was = now;
                }
                std::thread::sleep(RECORDING_POLL);
            }
        });
    if let Err(e) = spawned {
        STARTED.store(false, Ordering::SeqCst);
        warn!("The meeting shortcuts watch could not start: {e}");
    }
}

/// What a murmur shortcut does, from its binding id. `None`: not one of
/// murmur's (`NEXT_MODE_BINDING` goes through Handy's `ACTION_MAP`).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target<'a> {
    Mode(&'a str),
    Marker,
    Notebook,
}

pub(super) fn target(binding_id: &str) -> Option<Target<'_>> {
    if let Some(id) = binding_id.strip_prefix(MODE_BINDING_PREFIX) {
        return Some(Target::Mode(id));
    }
    match binding_id {
        MARKER_BINDING => Some(Target::Marker),
        NOTEBOOK_BINDING => Some(Target::Notebook),
        _ => None,
    }
}

/// A press of a murmur shortcut. Releases do nothing: a mode's shortcut is
/// a toggle on the Mac (`Coordinateur.basculer`), the meeting ones act on
/// the press.
pub(super) fn handle(app: &AppHandle, target: Target<'_>, hotkey: &str, is_pressed: bool) {
    if !is_pressed {
        return;
    }
    match target {
        Target::Mode(id) => crate::api::dictation::mode_shortcut_pressed(app, id, hotkey),
        Target::Marker => {
            if let Err(e) = crate::api::recording::add_meeting_marker(app.clone()) {
                warn!("Marker shortcut: {e}");
            }
        }
        Target::Notebook => {
            if let Err(e) = crate::api::recording::toggle_notebook(app) {
                warn!("Notebook shortcut: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::modes::default_modes;
    use crate::settings::get_default_settings;

    fn settings() -> AppSettings {
        let mut s = get_default_settings();
        s.murmur.modes = default_modes();
        s.murmur.modes[1].shortcut = Some("ctrl+alt+1".into());
        s.murmur.modes[2].shortcut = Some("  ".into());
        s.murmur.dictation.next_mode_shortcut = Some("ctrl+alt+n".into());
        s.murmur.meeting.marker_shortcut = Some("alt+m".into());
        s.murmur.meeting.notebook_shortcut = Some("alt+n".into());
        s
    }

    #[test]
    fn the_table_holds_the_next_mode_and_each_mode_with_a_shortcut() {
        let s = settings();
        let table = wanted(&s, false);
        let mode = format!("{MODE_BINDING_PREFIX}{}", s.murmur.modes[1].id);
        assert_eq!(
            table.keys().cloned().collect::<Vec<_>>(),
            vec![mode.clone(), NEXT_MODE_BINDING.to_string()]
        );
        assert_eq!(table[&mode], "ctrl+alt+1");
    }

    #[test]
    fn the_meeting_shortcuts_are_wanted_while_recording_only() {
        let s = settings();
        assert!(!wanted(&s, false).contains_key(MARKER_BINDING));
        let table = wanted(&s, true);
        assert_eq!(table[MARKER_BINDING], "alt+m");
        assert_eq!(table[NOTEBOOK_BINDING], "alt+n");
        let mut s = settings();
        s.murmur.meeting.notebook_shortcut = None;
        assert!(!wanted(&s, true).contains_key(NOTEBOOK_BINDING));
    }

    /// `apply` with a journal of the calls in place of the keyboard backend.
    fn run(registered: &mut Table, wanted: &Table, refuse: &[&str]) -> Vec<String> {
        let log = std::cell::RefCell::new(Vec::new());
        apply(
            registered,
            wanted,
            |id, keys| {
                log.borrow_mut().push(format!("+{id}={keys}"));
                if refuse.contains(&id) {
                    Err("taken".into())
                } else {
                    Ok(())
                }
            },
            |id, keys| {
                log.borrow_mut().push(format!("-{id}={keys}"));
                Ok(())
            },
        );
        log.into_inner()
    }

    fn table(pairs: &[(&str, &str)]) -> Table {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn only_the_difference_is_applied_and_removals_come_first() {
        let mut registered = table(&[("a", "alt+m"), ("b", "alt+n"), ("c", "f1")]);
        // a and b swap their keys, c stays, d is new.
        let wanted = table(&[("a", "alt+n"), ("b", "alt+m"), ("c", "f1"), ("d", "f2")]);
        let log = run(&mut registered, &wanted, &[]);
        assert_eq!(
            log,
            vec!["-a=alt+m", "-b=alt+n", "+a=alt+n", "+b=alt+m", "+d=f2"]
        );
        assert_eq!(registered, wanted);
        assert!(run(&mut registered, &wanted, &[]).is_empty());
    }

    #[test]
    fn a_refused_registration_is_tried_again_at_the_next_sync() {
        let mut registered = Table::new();
        let wanted = table(&[("a", "f1")]);
        run(&mut registered, &wanted, &["a"]);
        assert!(registered.is_empty());
        assert_eq!(run(&mut registered, &wanted, &[]), vec!["+a=f1"]);
    }

    #[test]
    fn the_meeting_shortcuts_come_and_go_with_the_recording() {
        let s = settings();
        let mut registered = Table::new();
        run(&mut registered, &wanted(&s, false), &[]);
        let started = run(&mut registered, &wanted(&s, true), &[]);
        assert_eq!(
            started,
            vec![
                format!("+{MARKER_BINDING}=alt+m"),
                format!("+{NOTEBOOK_BINDING}=alt+n")
            ]
        );
        let stopped = run(&mut registered, &wanted(&s, false), &[]);
        assert_eq!(
            stopped,
            vec![
                format!("-{MARKER_BINDING}=alt+m"),
                format!("-{NOTEBOOK_BINDING}=alt+n")
            ]
        );
        // Suspended: everything goes, and comes back on resume.
        let suspended = run(&mut registered, &Table::new(), &[]);
        assert_eq!(suspended.len(), 2);
        assert_eq!(run(&mut registered, &wanted(&s, false), &[]).len(), 2);
    }

    #[test]
    fn a_deleted_mode_loses_its_shortcut() {
        let mut s = settings();
        let mut registered = Table::new();
        run(&mut registered, &wanted(&s, false), &[]);
        let id = s.murmur.modes[1].id.clone();
        s.murmur.modes.remove(1);
        assert_eq!(
            run(&mut registered, &wanted(&s, false), &[]),
            vec![format!("-{MODE_BINDING_PREFIX}{id}=ctrl+alt+1")]
        );
    }

    #[test]
    fn binding_ids_name_their_target() {
        assert_eq!(target("mode:abc"), Some(Target::Mode("abc")));
        assert_eq!(target(MARKER_BINDING), Some(Target::Marker));
        assert_eq!(target(NOTEBOOK_BINDING), Some(Target::Notebook));
        assert_eq!(target(NEXT_MODE_BINDING), None);
        assert_eq!(target("transcribe"), None);
    }
}
