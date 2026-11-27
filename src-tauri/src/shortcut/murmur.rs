//! murmur's own global shortcuts, beside Handy's bindings: the next mode
//! and one per mode that has one. They are not in `AppSettings::bindings`:
//! the table to register is worked out from the murmur settings each time
//! (`sync_murmur_shortcuts`), and only the difference with what is
//! registered is applied.
//!
//! As on the Mac (`VueApp.swift`, `configurerRaccourcisModes`): a mode's
//! shortcut is removed as soon as the mode has none; everything that goes
//! is first removed, then the new ones are set, so that two shortcuts
//! swapping keys do not run into each other.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use log::error;
use tauri::AppHandle;

use crate::settings::{get_settings, AppSettings, ShortcutBinding};

/// Binding id of `DictationSettings::next_mode_shortcut`.
pub const NEXT_MODE_BINDING: &str = "next_mode";
/// Binding ids of the modes: this prefix, then the mode's id.
pub const MODE_BINDING_PREFIX: &str = "mode:";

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

/// The shortcuts murmur wants from `settings`. A blank shortcut is none.
fn wanted(settings: &AppSettings) -> Table {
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

/// Sets, moves or removes murmur's shortcuts after the settings or the
/// modes changed. Does nothing when all is in place.
pub fn sync_murmur_shortcuts(app: &AppHandle) {
    let settings = get_settings(app);
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    let wanted = if registry.suspended {
        Table::new()
    } else {
        wanted(&settings)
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

/// What a murmur shortcut does, from its binding id. `None`: not one of
/// murmur's (`NEXT_MODE_BINDING` goes through Handy's `ACTION_MAP`).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target<'a> {
    Mode(&'a str),
}

pub(super) fn target(binding_id: &str) -> Option<Target<'_>> {
    binding_id
        .strip_prefix(MODE_BINDING_PREFIX)
        .map(Target::Mode)
}

/// A press of a murmur shortcut. Releases do nothing: a mode's shortcut is
/// a toggle on the Mac (`Coordinateur.basculer`).
pub(super) fn handle(app: &AppHandle, target: Target<'_>, hotkey: &str, is_pressed: bool) {
    if !is_pressed {
        return;
    }
    match target {
        Target::Mode(id) => crate::api::dictation::mode_shortcut_pressed(app, id, hotkey),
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
        s
    }

    #[test]
    fn the_table_holds_the_next_mode_and_each_mode_with_a_shortcut() {
        let s = settings();
        let table = wanted(&s);
        let mode = format!("{MODE_BINDING_PREFIX}{}", s.murmur.modes[1].id);
        assert_eq!(
            table.keys().cloned().collect::<Vec<_>>(),
            vec![mode.clone(), NEXT_MODE_BINDING.to_string()]
        );
        assert_eq!(table[&mode], "ctrl+alt+1");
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
    fn a_deleted_mode_loses_its_shortcut_and_suspension_clears_all() {
        let mut s = settings();
        let mut registered = Table::new();
        run(&mut registered, &wanted(&s), &[]);
        let id = s.murmur.modes[1].id.clone();
        s.murmur.modes.remove(1);
        assert_eq!(
            run(&mut registered, &wanted(&s), &[]),
            vec![format!("-{MODE_BINDING_PREFIX}{id}=ctrl+alt+1")]
        );
        // Suspended: everything goes, and comes back on resume.
        assert_eq!(run(&mut registered, &Table::new(), &[]).len(), 1);
        assert_eq!(run(&mut registered, &wanted(&s), &[]).len(), 1);
    }

    #[test]
    fn binding_ids_name_their_target() {
        assert_eq!(target("mode:abc"), Some(Target::Mode("abc")));
        assert_eq!(target(NEXT_MODE_BINDING), None);
        assert_eq!(target("transcribe"), None);
    }
}
