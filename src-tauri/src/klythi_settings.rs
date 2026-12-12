//! klythi's own settings: the field `klythi` of `AppSettings`, read and
//! written as a whole by `api::settings`. Every field has a default, so a
//! store written by an older build still loads. Defaults follow the Mac
//! (`Reglages.swift`, `VueReglages.swift`, `Reunion.swift`, `ModeleTexte.swift`,
//! `FinTranscription.swift`). What Handy already holds (language, key, paste,
//! sounds, microphone, filler words, replacements, vocabulary, HUD style and
//! position, history limit, audio retention, meeting template, notes folder,
//! auto summary) stays in `AppSettings` with its commands.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::api::export::{ExportFormat, ExportOptions};
use crate::api::modes::{default_modes, Mode};
use crate::api::recording::PastilleAnchor;
use crate::api::text_model::{TextModelSource, DEFAULT_LOCAL_MODEL, OLLAMA_DEFAULT_URL};
use crate::api::windows::WindowFrame;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct KlythiSettings {
    /// The dictation modes, in order (`api::modes`). Never empty once
    /// validated.
    pub modes: Vec<Mode>,
    /// The mode chosen by hand. `None`: the first of the list.
    pub active_mode_id: Option<String>,
    pub dictation: DictationSettings,
    pub meeting: MeetingSettings,
    pub text_model: TextModelSettings,
    pub files: FileSettings,
}

impl Default for KlythiSettings {
    fn default() -> Self {
        Self {
            modes: default_modes(),
            active_mode_id: None,
            dictation: DictationSettings::default(),
            meeting: MeetingSettings::default(),
            text_model: TextModelSettings::default(),
            files: FileSettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct DictationSettings {
    /// Global shortcut of `api::modes::next_mode`, in Handy's binding format.
    /// `None`: none (the Mac's `combinaisonMode`).
    pub next_mode_shortcut: Option<String>,
    /// Write each dictation to the history (the Mac's `historiqueActif`).
    pub keep_history: bool,
    /// Entries older than this many days go to the trash; 0: never. At most
    /// 3650.
    pub history_days: u32,
    /// Days an entry stays in the trash, 1 to 365.
    pub trash_days: u32,
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            next_mode_shortcut: None,
            keep_history: true,
            history_days: 0,
            trash_days: 30,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct MeetingSettings {
    /// Propose a recording when a call app takes the microphone (the Mac's
    /// `detecterReunions`).
    pub detect_calls: bool,
    /// Transcribe and summarize as soon as the recording stops (the Mac's
    /// `enchainerArret`). Off: the pastille offers "Transcrire".
    pub process_after_stop: bool,
    pub pastille_anchor: PastilleAnchor,
    /// Give a known person's name to a voice that matches (the Mac's
    /// `reconnaitreVoix`).
    pub recognize_voices: bool,
    /// Instructions of the `perso` template, at most
    /// `api::voices::SUMMARY_INSTRUCTIONS_CHARS` (the Mac's
    /// `consigneCompteRendu`).
    pub summary_instructions: String,
    /// `AppRef::id` of the apps whose calls are recorded without asking.
    pub always_record_apps: Vec<String>,
    /// `AppRef::id` of the apps never proposed.
    pub never_record_apps: Vec<String>,
    /// Shortcuts active while recording only. The Mac's defaults: Option+M
    /// and Option+N (Alt on Windows).
    pub marker_shortcut: Option<String>,
    pub notebook_shortcut: Option<String>,
    /// Last frame of the carnet; `None`: `CARNET_DEFAULT_SIZE`, centered.
    pub carnet_frame: Option<WindowFrame>,
}

/// The Alt key in Handy's binding format.
#[cfg(target_os = "macos")]
const ALT: &str = "option";
#[cfg(not(target_os = "macos"))]
const ALT: &str = "alt";

impl Default for MeetingSettings {
    fn default() -> Self {
        Self {
            detect_calls: false,
            process_after_stop: true,
            pastille_anchor: PastilleAnchor::Auto,
            recognize_voices: true,
            summary_instructions: String::new(),
            always_record_apps: Vec::new(),
            never_record_apps: Vec::new(),
            marker_shortcut: Some(format!("{ALT}+m")),
            notebook_shortcut: Some(format!("{ALT}+n")),
            carnet_frame: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct TextModelSettings {
    /// The Mac defaults to Apple Intelligence, which klythi does not have.
    pub source: TextModelSource,
    /// A file name of `LOCAL_CATALOG`, or the absolute path of a `.gguf`.
    pub local_model: String,
    pub ollama_url: String,
    /// Empty: none chosen (the first listed is taken on the Models screen).
    pub ollama_model: String,
}

impl Default for TextModelSettings {
    fn default() -> Self {
        Self {
            source: TextModelSource::Local,
            local_model: DEFAULT_LOCAL_MODEL.to_string(),
            ollama_url: OLLAMA_DEFAULT_URL.to_string(),
            ollama_model: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct FileSettings {
    /// Language of transcribed files and meetings; `None`: the dictation's
    /// (`AppSettings::selected_language`), as the Mac's `langueFichiers`.
    pub language: Option<String>,
    /// Merge repeated segments after each transcription (`nettoyerAuto`).
    pub auto_cleanup: bool,
    /// Export each finished file in `auto_export_formats` (`exportAuto`).
    pub auto_export: bool,
    pub auto_export_formats: Vec<ExportFormat>,
    /// `None`: next to the media.
    pub auto_export_dir: Option<String>,
    /// The layout of every export, as the Mac keeps it.
    pub export_options: ExportOptions,
}

impl Default for FileSettings {
    fn default() -> Self {
        Self {
            language: None,
            auto_cleanup: false,
            auto_export: false,
            auto_export_formats: vec![ExportFormat::Txt],
            auto_export_dir: None,
            export_options: ExportOptions::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_without_klythi_fields_takes_the_defaults_of_the_mac() {
        let settings: KlythiSettings =
            serde_json::from_str(r#"{"meeting":{"detect_calls":true}}"#).unwrap();
        assert!(settings.meeting.detect_calls);
        assert!(settings.meeting.process_after_stop && settings.meeting.recognize_voices);
        assert_eq!(settings.modes.len(), 4);
        assert_eq!(settings.dictation.trash_days, 30);
        assert_eq!(settings.text_model.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(settings.files.auto_export_formats, vec![ExportFormat::Txt]);
    }
}
