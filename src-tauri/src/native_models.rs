//! klythi: the models built into macOS, on the device only, as on the Mac
//! (`Moteur.apple`): the model of Apple Intelligence for the text
//! (FoundationModels, macOS 26) and the speech recognition of macOS for the
//! transcription (SpeechAnalyzer on macOS 26, SFSpeechRecognizer on the
//! device before). Both live in the Swift bridge (`swift/`), built on
//! Apple Silicon only; everywhere else they read as unavailable.
//!
//! The speech recognizer is a transcription model like the others: an entry
//! `APPLE_SPEECH_MODEL_ID` in the model registry, whose path is
//! `APPLE_SPEECH_PATH`. The transcription worker sees that path and runs the
//! bridge instead of transcribe.cpp, so cancel, chunks, voices and the
//! history work as with any model.

use std::path::Path;

/// Id of the speech recognition of macOS in the model registry.
pub const APPLE_SPEECH_MODEL_ID: &str = "apple-speech";
/// What the registry gives as its path: no file, a name the worker knows.
pub const APPLE_SPEECH_PATH: &str = "klythi-native://apple-speech";
/// The languages the recognizers of macOS 26 have on the device (Apple's
/// list for `SpeechTranscriber`); the older recognizer has a subset of them.
pub const APPLE_SPEECH_LANGUAGES: &[&str] = &["en", "fr", "de", "es", "it", "pt", "ja", "ko", "zh"];

/// Whether `path` names the speech recognition of macOS.
pub fn is_apple_speech(path: &Path) -> bool {
    path.as_os_str() == APPLE_SPEECH_PATH
}

/// Which recognizer of macOS transcribes here.
// Only the Mac's bridge gives every variant.
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    allow(dead_code)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechEngine {
    /// None: not a Mac with Apple Silicon, or no recognizer on the device.
    None,
    /// SFSpeechRecognizer on the device (before macOS 26); asks for the
    /// speech recognition permission.
    Recognizer,
    /// SpeechAnalyzer (macOS 26 and later).
    Analyzer,
}

/// Why Apple Intelligence can or cannot answer.
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    allow(dead_code)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAvailability {
    Available,
    /// macOS older than 26, a build without it, or not a Mac.
    OldSystem,
    /// A Mac that cannot run it.
    NotEligible,
    /// Turned off in the settings of macOS.
    TurnedOff,
    /// Its model is still downloading.
    NotReady,
    Other,
}

/// The speech recognition permission of macOS.
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    allow(dead_code)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechPermission {
    Denied,
    Granted,
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod imp {
    use super::{SpeechEngine, SpeechPermission, TextAvailability};
    use crate::apple_intelligence as bridge;

    pub fn speech_engine() -> SpeechEngine {
        match bridge::speech_engine() {
            2 => SpeechEngine::Analyzer,
            1 => SpeechEngine::Recognizer,
            _ => SpeechEngine::None,
        }
    }

    pub fn request_speech_permission() -> SpeechPermission {
        match bridge::request_speech_authorization() {
            3 => SpeechPermission::Granted,
            _ => SpeechPermission::Denied,
        }
    }

    pub fn transcribe(samples: &[f32], language: &str) -> Result<String, String> {
        bridge::speech_transcribe(samples, language)
    }

    pub fn text_availability() -> TextAvailability {
        match bridge::text_status() {
            0 => TextAvailability::Available,
            1 => TextAvailability::OldSystem,
            2 => TextAvailability::NotEligible,
            3 => TextAvailability::TurnedOff,
            4 => TextAvailability::NotReady,
            _ => TextAvailability::Other,
        }
    }

    pub fn text_respond(instructions: &str, text: &str) -> Result<String, String> {
        bridge::text_respond(instructions, text)
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
mod imp {
    use super::{SpeechEngine, SpeechPermission, TextAvailability};

    const UNAVAILABLE: &str = "unavailable";

    pub fn speech_engine() -> SpeechEngine {
        SpeechEngine::None
    }

    pub fn request_speech_permission() -> SpeechPermission {
        SpeechPermission::Denied
    }

    pub fn transcribe(_samples: &[f32], _language: &str) -> Result<String, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn text_availability() -> TextAvailability {
        TextAvailability::OldSystem
    }

    pub fn text_respond(_instructions: &str, _text: &str) -> Result<String, String> {
        Err(UNAVAILABLE.to_string())
    }
}

/// Which recognizer of macOS transcribes on this machine.
pub fn speech_engine() -> SpeechEngine {
    imp::speech_engine()
}

/// Asks macOS for the speech recognition permission if it never asked, and
/// waits for the answer. Only `SpeechEngine::Recognizer` needs it;
/// SpeechAnalyzer runs without. Slow: call it off the main thread.
pub fn request_speech_permission() -> SpeechPermission {
    imp::request_speech_permission()
}

/// Transcribes 16 kHz mono samples on the device, in `language` (an ISO or
/// BCP-47 code; empty for the language of the Mac). Slow: the transcription
/// worker calls it. The error is a code of the bridge
/// (`unsupported_language`, `not_authorized`, `unavailable`) or the reason
/// macOS gave.
pub fn transcribe(samples: &[f32], language: &str) -> Result<String, String> {
    imp::transcribe(samples, language)
}

/// Whether Apple Intelligence can answer now.
pub fn text_availability() -> TextAvailability {
    imp::text_availability()
}

/// One answer of Apple Intelligence to `text`, following `instructions`.
/// Slow: call it off the main thread.
pub fn text_respond(instructions: &str, text: &str) -> Result<String, String> {
    imp::text_respond(instructions, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn only_the_sentinel_path_is_the_speech_recognition_of_macos() {
        assert!(is_apple_speech(&PathBuf::from(APPLE_SPEECH_PATH)));
        assert!(!is_apple_speech(&PathBuf::from("/models/apple-speech")));
        assert!(!is_apple_speech(&PathBuf::from("ggml-small.bin")));
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    #[test]
    fn elsewhere_than_on_a_mac_nothing_is_there() {
        assert_eq!(speech_engine(), SpeechEngine::None);
        assert_eq!(text_availability(), TextAvailability::OldSystem);
        assert!(transcribe(&[0.0; 16], "fr").is_err());
        assert!(text_respond("a", "b").is_err());
    }
}
