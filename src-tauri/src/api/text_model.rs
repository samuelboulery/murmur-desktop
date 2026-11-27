// Filled by workstream T (text model: llama-server, catalog, downloads).

//! The text model behind the modes, the reports, the titles and the
//! questions. Three sources (`TextModelSource`, kept in
//! `MurmurSettings::text_model`):
//! - `Local`: a GGUF model served by the bundled `llama-server` on
//!   `127.0.0.1:LOCAL_PORT`, started at the first request and stopped after
//!   `IDLE_STOP_SECS` without one, as on the Mac (`MoteurLocal`).
//! - `Ollama`: a model already installed in Ollama, at
//!   `TextModelSettings::ollama_url`.
//! - `Remote`: Handy's active post-processing provider.
//!
//! The Mac has Apple Intelligence, the local model and Ollama, and defaults
//! to Apple Intelligence; murmur has no Apple source and defaults to `Local`.
//! The remote source, the trial and the cancel of a download are murmur's
//! own (the brief asks for them). `TextModelSettings::local_model` is a
//! catalog file name or, as on the Mac, the absolute path of a `.gguf` the
//! user picked (`set_murmur_settings` checks its `GGUF` magic). An Ollama
//! address that is not local (`localhost`, `127.0.0.1`, `::1`, `*.local`)
//! gets the Mac's warning on screen: the text would leave the machine.
//!
//! Already there and kept (Handy) for the `Remote` source:
//! `shortcut::set_post_process_provider`,
//! `change_post_process_base_url_setting`,
//! `change_post_process_model_setting`, `fetch_post_process_models`, and
//! `change_post_process_api_key_setting(provider_id, api_key)`, which is the
//! one way to store a key (an empty string clears it). Keys live where Handy
//! keeps them, `AppSettings::post_process_api_keys`; this module never
//! returns one: `TextModelStatus::api_key_set` says only whether it is there.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{not_implemented, ApiResult};

pub const LLAMA_SERVER: &str = "llama-server";
pub const LOCAL_PORT: u16 = 11436;
pub const OLLAMA_DEFAULT_URL: &str = "http://127.0.0.1:11434";
/// A cold 4 GB model needs time to load.
pub const SERVER_START_TIMEOUT_SECS: u64 = 180;
pub const IDLE_STOP_SECS: u64 = 300;
pub const REQUEST_TIMEOUT_SECS: u64 = 300;
/// The catalog's first entry, chosen on a fresh install.
pub const DEFAULT_LOCAL_MODEL: &str = "gemma-4-E2B-it-Q4_0.gguf";

/// A downloadable GGUF model: file name (also its id), label, Hugging Face
/// repository, size in bytes, sha256. The Mac's `MoteurLocal.catalogue`.
pub const LOCAL_CATALOG: &[(&str, &str, &str, u64, &str)] = &[
    (
        "gemma-4-E2B-it-Q4_0.gguf",
        "Gemma 4 E2B",
        "ggml-org/gemma-4-E2B-it-GGUF",
        2_841_481_184,
        "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
    ),
    (
        "Qwen3-1.7B-Q4_K_M.gguf",
        "Qwen3 1,7B",
        "ggml-org/Qwen3-1.7B-GGUF",
        1_282_439_264,
        "d2387ca2dbfee2ffabce7120d3770dadca0b293052bc2f0e138fdc940d9bc7b5",
    ),
    (
        "gemma-4-E4B-it-Q4_0.gguf",
        "Gemma 4 E4B",
        "ggml-org/gemma-4-E4B-it-GGUF",
        4_590_807_392,
        "a555b900214b477d8880e7832e0b8925e139b0159640036b09fe472b6f2097f2",
    ),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TextModelSource {
    #[default]
    Local,
    Ollama,
    Remote,
}

/// One model of the local catalog, with what is on disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LocalTextModel {
    /// The GGUF file name, as kept in `TextModelSettings::local_model`.
    pub id: String,
    pub label: String,
    pub size_bytes: u64,
    /// The file is there at its full size.
    pub installed: bool,
    pub downloading: bool,
    /// The one `TextModelSettings::local_model` names.
    pub selected: bool,
}

/// The bundled server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TextServerState {
    /// Not running: never asked, or stopped after `IDLE_STOP_SECS`.
    Stopped,
    /// Loading the model.
    Starting {
        model: String,
    },
    Running {
        model: String,
    },
    /// It could not start; the message quotes the end of its log.
    Failed {
        message: String,
    },
}

/// Why the chosen text model cannot answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TextModelProblem {
    /// `llama-server` is not in the bundle.
    ToolMissing,
    /// No local model is chosen.
    NoLocalModel,
    /// The chosen local model is not downloaded.
    NotDownloaded,
    /// No Ollama model is chosen.
    NoOllamaModel,
    /// The Ollama address is not a URL.
    BadOllamaUrl,
    /// No remote provider or no model is chosen.
    NoRemoteModel,
    /// The remote provider needs a key and has none.
    NoApiKey,
}

/// The text model as the settings and the Models screen show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TextModelStatus {
    pub source: TextModelSource,
    /// Displayed name of the model in use; empty when none is chosen.
    pub model: String,
    /// `None`: usable.
    pub problem: Option<TextModelProblem>,
    pub server: TextServerState,
    /// The remote provider in use has a key stored. Never the key.
    pub api_key_set: bool,
}

/// Which family a downloading model belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelFamily {
    /// A GGUF of `LOCAL_CATALOG`.
    Text,
    /// One of the two voice models (`api::aux_models`).
    Voice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DownloadStatus {
    Downloading {
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    /// Checking the sha256.
    Verifying,
    Done,
    Cancelled,
    Failed {
        message: String,
    },
}

/// The one progress event of the downloads of this contract, text and voice
/// models alike. At most ten a second per model while downloading. Handy's
/// transcription models keep their own `model-download-*` events.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
pub struct ModelDownload {
    pub family: ModelFamily,
    /// `LocalTextModel::id` or `AuxModel::id`.
    pub model_id: String,
    pub status: DownloadStatus,
}

/// The answer of a trial. murmur's own: the Mac has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TextModelTest {
    pub answer: String,
    pub elapsed_ms: u64,
}

/// The chosen source, whether it can answer, and the server's state.
#[tauri::command]
#[specta::specta]
pub fn get_text_model_status() -> ApiResult<TextModelStatus> {
    Err(not_implemented("get_text_model_status"))
}

/// The local catalog with what is on disk.
#[tauri::command]
#[specta::specta]
pub fn list_local_text_models() -> ApiResult<Vec<LocalTextModel>> {
    Err(not_implemented("list_local_text_models"))
}

/// Starts downloading a catalog model and returns at once; progress, end and
/// failure arrive as `ModelDownload`. The file is checked (size, sha256)
/// before it takes its name (the Mac's checks: size, `GGUF` magic, sha256;
/// a mismatch throws the file away). From
/// `https://huggingface.co/{repo}/resolve/main/{file}`. `NotFound`; `Busy`
/// when it is already downloading.
#[tauri::command]
#[specta::specta]
pub fn download_text_model(id: String) -> ApiResult<()> {
    Err(not_implemented("download_text_model"))
}

/// Cancels a download and removes the partial file. `NotFound` when that
/// model is not downloading. Emits `ModelDownload` (`Cancelled`).
#[tauri::command]
#[specta::specta]
pub fn cancel_text_model_download(id: String) -> ApiResult<()> {
    Err(not_implemented("cancel_text_model_download"))
}

/// Deletes a downloaded model; stops the server first when it serves it.
/// `NotFound`.
#[tauri::command]
#[specta::specta]
pub fn delete_text_model(id: String) -> ApiResult<()> {
    Err(not_implemented("delete_text_model"))
}

/// The models installed in the Ollama at `base_url`. `InvalidInput` for a
/// bad URL; `Network` when nothing answers there.
#[tauri::command]
#[specta::specta]
pub fn list_ollama_models(base_url: String) -> ApiResult<Vec<String>> {
    Err(not_implemented("list_ollama_models"))
}

/// Starts the bundled server with the chosen local model and returns once it
/// answers. `MissingTool`; `NoTextModel` when the model is not on disk;
/// `Internal` with the end of the server's log when it does not come up.
/// Emits `TextServerState`.
#[tauri::command]
#[specta::specta]
pub fn start_text_server() -> ApiResult<()> {
    Err(not_implemented("start_text_server"))
}

/// Stops the bundled server and frees its memory. Emits `TextServerState`.
#[tauri::command]
#[specta::specta]
pub fn stop_text_server() -> ApiResult<()> {
    Err(not_implemented("stop_text_server"))
}

/// Sends one short fixed request to the chosen source and returns the answer
/// and the time it took. `NoTextModel`; `Network`; `Busy` when a job holds
/// the model.
#[tauri::command]
#[specta::specta]
pub fn test_text_model() -> ApiResult<TextModelTest> {
    Err(not_implemented("test_text_model"))
}

/// Seam for workstreams D, P and L, not a command: one answer of the chosen
/// text model, `<think>` blocks removed. Blocks; call it from a thread of its
/// own. Starts the local server when needed. `NoTextModel`, `Network`,
/// `Cancelled`.
pub fn ask(app: &tauri::AppHandle, instructions: &str, text: &str) -> ApiResult<String> {
    Err(not_implemented("text_model::ask"))
}
