//! murmur: the contract between the interface and the core.
//!
//! Every command, type and event the screens need lives here, one file per
//! domain. The bodies are stubs that return [`not_implemented`]; each file
//! names, on its first line, the workstream that fills it. `docs/contrat.md`
//! is the readable version of this module and says which screen calls what.
//!
//! Rules for whoever fills a stub:
//! - Do not change a signature, a type or an event without changing
//!   `docs/contrat.md` and regenerating `src/bindings.ts` in the same commit.
//! - Add the state a command needs (`AppHandle`, `State<...>`) as parameters:
//!   they do not show in the bindings.
//! - Return [`ApiError`], never a bare `String`.
//! - Remove the file's `#[allow(...)]` below once its last stub is filled.

use serde::{Deserialize, Serialize};
use specta::Type;

// Stubs do not read their parameters or build their return types yet.
#[allow(dead_code, unused_variables)]
pub mod aux_models;
#[allow(dead_code, unused_variables)]
pub mod dictation;
#[allow(dead_code, unused_variables)]
pub mod export;
#[allow(dead_code, unused_variables)]
pub mod files;
#[allow(dead_code, unused_variables)]
pub mod history;
#[allow(dead_code, unused_variables)]
pub mod library;
#[allow(dead_code, unused_variables)]
pub mod modes;
#[allow(dead_code, unused_variables)]
pub mod recording;
#[allow(dead_code, unused_variables)]
pub mod settings;
#[allow(dead_code, unused_variables)]
pub mod text_model;
#[allow(dead_code, unused_variables)]
pub mod voices;
#[allow(dead_code, unused_variables)]
pub mod windows;

// The folder names below are used once L, T and P fill their stubs.

/// Folder names under the app's data folder (`portable::app_data_dir`).
/// The library and the recordings keep the names the fork already uses, which
/// are the Mac app's.
#[allow(dead_code)]
pub const LIBRARY_DIR: &str = "bibliotheque";
#[allow(dead_code)]
pub const RECORDINGS_DIR: &str = "enregistrements";
/// Text models (GGUF) and the two voice models (ONNX). Apart from Handy's
/// `models` folder, which the transcription model manager scans.
#[allow(dead_code)]
pub const MODELS_DIR: &str = "modeles";
/// Voiceprints of the people already named, next to the library files as on
/// the Mac.
#[allow(dead_code)]
pub const VOICEPRINTS_FILE: &str = "voix.empreintes";

/// What a failed command is about. The interface branches on this, never on
/// the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ApiErrorCode {
    /// The stub has not been filled yet.
    NotImplemented,
    /// The id names nothing: a mode, a dictation, a project, a job, a model.
    NotFound,
    /// The arguments are refused; the message says which and why.
    InvalidInput,
    /// Something else holds what the command needs: a recording is running,
    /// a download is under way, the project is being transcribed.
    Busy,
    /// No text model is usable: none chosen, not downloaded, no key.
    NoTextModel,
    /// No transcription model is chosen or loaded.
    NoTranscriptionModel,
    /// A voice model is not downloaded.
    MissingModel,
    /// A helper binary (`llama-server`, `murmur-voix`) is not in the bundle.
    MissingTool,
    /// The system refused: microphone, accessibility, file access.
    PermissionDenied,
    /// The platform cannot do this (yet).
    Unsupported,
    /// The user cancelled the work.
    Cancelled,
    /// A file could not be read or written.
    Io,
    /// A download or a model server could not be reached.
    Network,
    /// Anything else. The message carries the detail.
    Internal,
}

/// The one error every command of this module returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ApiError {
    pub code: ApiErrorCode,
    /// English, for the log and for a detail line. The interface shows its own
    /// translated text for the code.
    pub message: String,
}

impl ApiError {
    pub fn new(code: ApiErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

pub type ApiResult<T> = Result<T, ApiError>;

/// What a stub returns until its workstream fills it.
pub fn not_implemented(command: &str) -> ApiError {
    ApiError::new(
        ApiErrorCode::NotImplemented,
        format!("{command} is not implemented yet"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_reaches_the_interface_as_a_code_and_a_message() {
        let error = not_implemented("list_modes");
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["code"], "not_implemented");
        assert_eq!(json["message"], "list_modes is not implemented yet");
    }
}
