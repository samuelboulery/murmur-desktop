// Filled by workstream T (text model: llama-server, catalog, downloads).

//! The text model behind the modes, the reports, the titles and the
//! questions. Two sources (`TextModelSource`, kept in
//! `KlythiSettings::text_model`):
//! - `Local`: a GGUF model served by the bundled `llama-server` on
//!   `127.0.0.1:LOCAL_PORT`, started at the first request and stopped after
//!   `IDLE_STOP_SECS` without one, as on the Mac (`MoteurLocal`).
//! - `Ollama`: a model already installed in Ollama, at
//!   `TextModelSettings::ollama_url`.
//!
//! No online service: Handy's providers (OpenAI and the others) are not a
//! source here, so that no dictation and no meeting leaves the machine
//! unless the user points Ollama at another one. A store that still says
//! `remote` reads as `Local`.
//!
//! - `Apple`: the model of Apple Intelligence, on the Mac only (macOS 26,
//!   Apple Silicon), through the Swift bridge (`native_models`).
//!
//! The Mac defaults to Apple Intelligence; klythi defaults to `Local`, the
//! one source every platform has.
//! The trial and the cancel of a download are klythi's own (the brief asks
//! for them). `TextModelSettings::local_model` is a
//! catalog file name or, as on the Mac, the absolute path of a `.gguf` the
//! user picked (`set_klythi_settings` checks its `GGUF` magic). An Ollama
//! address that is not local (`localhost`, `127.0.0.1`, `::1`, `*.local`)
//! gets the Mac's warning on screen: the text would leave the machine.

#[path = "../text_model/mod.rs"]
pub(crate) mod engine;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use klythi_core::summary;
use klythi_core::text_models::{strip_thinking, Model, CATALOG};
use log::warn;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use self::engine::server::{self, Layout, Supervisor, SystemHost};
use self::engine::{client, download};
use super::{ApiError, ApiErrorCode, ApiResult, MODELS_DIR};
use crate::settings::{get_settings, AppSettings};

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
// Kept for the test that holds it against `klythi_core::text_models::CATALOG`,
// the one the app reads.
#[cfg(test)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TextModelSource {
    #[default]
    Local,
    Ollama,
    /// Apple Intelligence (FoundationModels), on the device.
    Apple,
}

/// Written by hand for one reason: a store from before the online services
/// were taken out may say `remote`. It reads as `Local`, so that the rest of
/// the settings is kept.
impl<'de> Deserialize<'de> for TextModelSource {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        match name.as_str() {
            "local" | "remote" => Ok(Self::Local),
            "ollama" => Ok(Self::Ollama),
            "apple" => Ok(Self::Apple),
            other => Err(serde::de::Error::unknown_variant(
                other,
                &["local", "ollama", "apple"],
            )),
        }
    }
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
    /// Apple Intelligence needs macOS 26 (or this is not a Mac).
    AppleNeedsNewerMacos,
    /// This Mac cannot run Apple Intelligence.
    AppleNotEligible,
    /// Apple Intelligence is turned off in the settings of macOS.
    AppleTurnedOff,
    /// The model of Apple Intelligence is still downloading.
    AppleNotReady,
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

/// The answer of a trial. klythi's own: the Mac has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TextModelTest {
    pub answer: String,
    pub elapsed_ms: u64,
}

/// The fixed request of `test_text_model`, neutral and short.
const TRIAL_INSTRUCTIONS: &str = "Answer in one short sentence.";
const TRIAL_TEXT: &str = "Say hello.";

type Server = Supervisor<SystemHost>;
static SERVER: OnceLock<Server> = OnceLock::new();

/// The app's one bundled server, created at its first use; its state goes
/// out as `TextServerState`.
pub(crate) fn server(app: &AppHandle) -> &'static Server {
    let server = SERVER.get_or_init(|| {
        let app = app.clone();
        Supervisor::new(
            SystemHost,
            LOCAL_PORT,
            server::variants(),
            Box::new(move |state| {
                if let Err(e) = state.clone().emit(&app) {
                    warn!("TextServerState could not be sent: {e}");
                }
            }),
        )
    });
    server.watch();
    server
}

/// Stops the bundled server. For the app's exit (`RunEvent::Exit`): without
/// it the server outlives klythi until the next launch finds it.
pub fn shutdown() {
    if let Some(server) = SERVER.get() {
        // Not `stop`: it waits for the request under way, minutes for a
        // report, on the thread that closes the window.
        server.close();
    }
}

/// Stops a `llama-server` left by a klythi that crashed or was killed: it
/// would hold gigabytes until the next text request. For the launch, on a
/// thread of its own (it waits for the process to end).
pub fn stop_leftover_server(app: &AppHandle) {
    if let Ok(layout) = layout(app) {
        server::stop_orphan(&SystemHost, &layout.pid_file());
    }
}

fn io_error(what: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ApiErrorCode::Io, format!("{what}: {e}"))
}

/// The engines bundled under `resources/llama`, and the data folder.
pub(crate) fn layout(app: &AppHandle) -> ApiResult<Layout> {
    let engines = app
        .path()
        .resolve("resources/llama", tauri::path::BaseDirectory::Resource)
        .map_err(|e| {
            ApiError::new(
                ApiErrorCode::MissingTool,
                format!("text engine not installed: {e}"),
            )
        })?;
    let data = crate::portable::app_data_dir(app).map_err(|e| io_error("app data folder", e))?;
    Ok(Layout { engines, data })
}

/// `modeles/` in the data folder (decision 1 of the contract).
pub(crate) fn models_dir(app: &AppHandle) -> ApiResult<PathBuf> {
    let data = crate::portable::app_data_dir(app).map_err(|e| io_error("app data folder", e))?;
    Ok(data.join(MODELS_DIR))
}

fn catalog_model(id: &str) -> Option<&'static Model> {
    CATALOG.iter().find(|m| m.id == id)
}

/// The GGUF a `TextModelSettings::local_model` names: an absolute path is
/// taken as it is, anything else must be a catalog file
/// (`MoteurLocal.chemin`, MoteurLocal.swift).
pub fn local_model_path(choice: &str, models: &Path) -> Option<PathBuf> {
    let choice = choice.trim();
    if choice.is_empty() {
        return None;
    }
    if Path::new(choice).is_absolute() {
        return Some(PathBuf::from(choice));
    }
    catalog_model(choice).map(|m| models.join(m.id))
}

/// Where the local source runs: the engines and the chosen GGUF.
pub(crate) fn local_target(
    app: &AppHandle,
    settings: &AppSettings,
) -> ApiResult<(Layout, PathBuf)> {
    let layout = layout(app)?;
    let model = local_model_path(&settings.klythi.text_model.local_model, &models_dir(app)?)
        .ok_or_else(|| {
            ApiError::new(
                ApiErrorCode::NoTextModel,
                "no local text model chosen: pick one in Models",
            )
        })?;
    Ok((layout, model))
}

/// Characters of text one request may carry (`Resume.plafond`,
/// Traitements.swift): 12 000 for the bundled engine, 40 000 for Ollama.
/// For whoever cuts a long text in parts before `ask` (`summary::chunks`).
pub fn input_limit(settings: &AppSettings) -> usize {
    super::modes::text_limit(settings.klythi.text_model.source)
}

/// Why Apple Intelligence cannot answer now; `None`: it can.
fn apple_problem() -> Option<TextModelProblem> {
    use crate::native_models::{text_availability, TextAvailability};
    match text_availability() {
        TextAvailability::Available => None,
        TextAvailability::OldSystem => Some(TextModelProblem::AppleNeedsNewerMacos),
        TextAvailability::NotEligible | TextAvailability::Other => {
            Some(TextModelProblem::AppleNotEligible)
        }
        TextAvailability::TurnedOff => Some(TextModelProblem::AppleTurnedOff),
        TextAvailability::NotReady => Some(TextModelProblem::AppleNotReady),
    }
}

/// Why the chosen source cannot answer (`PreferencesModele.indisponibilite`,
/// ModeleTexte.swift). `None`: usable.
fn problem(
    settings: &AppSettings,
    layout: &Layout,
    models: &Path,
    variants: &'static [&'static str],
) -> Option<TextModelProblem> {
    let config = &settings.klythi.text_model;
    match config.source {
        TextModelSource::Local => {
            if layout.pick(variants).is_err() {
                return Some(TextModelProblem::ToolMissing);
            }
            let Some(path) = local_model_path(&config.local_model, models) else {
                return Some(TextModelProblem::NoLocalModel);
            };
            (!path.is_file()).then_some(TextModelProblem::NotDownloaded)
        }
        TextModelSource::Ollama => {
            if config.ollama_model.trim().is_empty() {
                Some(TextModelProblem::NoOllamaModel)
            } else if client::service_url(&config.ollama_url, "/api/tags").is_err() {
                Some(TextModelProblem::BadOllamaUrl)
            } else {
                None
            }
        }
        TextModelSource::Apple => apple_problem(),
    }
}

fn problem_of(app: &AppHandle, settings: &AppSettings) -> Option<TextModelProblem> {
    if settings.klythi.text_model.source == TextModelSource::Apple {
        return apple_problem();
    }
    match (layout(app), models_dir(app)) {
        (Ok(layout), Ok(models)) => problem(settings, &layout, &models, server::variants()),
        _ => Some(TextModelProblem::ToolMissing),
    }
}

/// True when the chosen text model can answer: for the callers that offer
/// a summary only when it can be written.
pub fn usable(app: &AppHandle) -> bool {
    problem_of(app, &get_settings(app)).is_none()
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| ApiError::new(ApiErrorCode::Internal, format!("the task stopped: {e}")))?
}

/// The chosen source, whether it can answer, and the server's state.
#[tauri::command]
#[specta::specta]
pub fn get_text_model_status(app: AppHandle) -> ApiResult<TextModelStatus> {
    let settings = get_settings(&app);
    let config = &settings.klythi.text_model;
    let model = match config.source {
        TextModelSource::Local => {
            let choice = config.local_model.trim();
            match catalog_model(choice) {
                Some(m) => m.label.to_string(),
                None => Path::new(choice)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            }
        }
        TextModelSource::Ollama => config.ollama_model.trim().to_string(),
        TextModelSource::Apple => "Apple Intelligence".to_string(),
    };
    Ok(TextModelStatus {
        source: config.source,
        model,
        problem: problem_of(&app, &settings),
        server: SERVER.get().map_or(TextServerState::Stopped, |s| s.state()),
    })
}

/// The local catalog with what is on disk.
#[tauri::command]
#[specta::specta]
pub fn list_local_text_models(app: AppHandle) -> ApiResult<Vec<LocalTextModel>> {
    let models = models_dir(&app)?;
    let settings = get_settings(&app);
    let selected = settings.klythi.text_model.local_model.trim();
    Ok(CATALOG
        .iter()
        .map(|m| LocalTextModel {
            id: m.id.to_string(),
            label: m.label.to_string(),
            size_bytes: m.bytes,
            installed: download::installed(m, &models),
            downloading: download::is_downloading(m.id),
            selected: m.id == selected,
        })
        .collect())
}

fn not_in_catalog(id: &str) -> ApiError {
    ApiError::new(
        ApiErrorCode::NotFound,
        format!("no text model {id} in the catalog"),
    )
}

/// Starts downloading a catalog model and returns at once; progress, end and
/// failure arrive as `ModelDownload`. The file is checked (size, sha256)
/// before it takes its name (the Mac's checks: size, `GGUF` magic, sha256;
/// a mismatch throws the file away). From
/// `https://huggingface.co/{repo}/resolve/main/{file}`. `NotFound`; `Busy`
/// when it is already downloading.
#[tauri::command]
#[specta::specta]
pub fn download_text_model(app: AppHandle, id: String) -> ApiResult<()> {
    let model = catalog_model(&id).ok_or_else(|| not_in_catalog(&id))?;
    download::start(&app, ModelFamily::Text, model, models_dir(&app)?)
}

/// Cancels a download and removes the partial file. `NotFound` when that
/// model is not downloading. Emits `ModelDownload` (`Cancelled`).
#[tauri::command]
#[specta::specta]
pub fn cancel_text_model_download(id: String) -> ApiResult<()> {
    if download::cancel(&id) {
        Ok(())
    } else {
        Err(ApiError::new(
            ApiErrorCode::NotFound,
            format!("{id} is not downloading"),
        ))
    }
}

/// Deletes a downloaded model; stops the server first when it serves it.
/// `NotFound`.
#[tauri::command]
#[specta::specta]
pub async fn delete_text_model(app: AppHandle, id: String) -> ApiResult<()> {
    let model = catalog_model(&id).ok_or_else(|| not_in_catalog(&id))?;
    let path = models_dir(&app)?.join(model.id);
    if !path.is_file() {
        return Err(ApiError::new(
            ApiErrorCode::NotFound,
            format!("{id} is not downloaded"),
        ));
    }
    blocking(move || {
        if let Some(server) = SERVER.get().filter(|s| s.serves(&path)) {
            server.stop();
        }
        std::fs::remove_file(&path).map_err(|e| io_error(&path.display().to_string(), e))
    })
    .await
}

/// The models installed in the Ollama at `base_url`. `InvalidInput` for a
/// bad URL; `Network` when nothing answers there.
#[tauri::command]
#[specta::specta]
pub async fn list_ollama_models(base_url: String) -> ApiResult<Vec<String>> {
    blocking(move || client::ollama_models(&base_url)).await
}

/// Starts the bundled server with the chosen local model and returns once it
/// answers. `MissingTool`; `NoTextModel` when the model is not on disk;
/// `Internal` with the end of the server's log when it does not come up.
/// Emits `TextServerState`.
#[tauri::command]
#[specta::specta]
pub async fn start_text_server(app: AppHandle) -> ApiResult<()> {
    blocking(move || {
        let (layout, model) = local_target(&app, &get_settings(&app))?;
        server(&app).with(&layout, &model, &|_| Ok(()))
    })
    .await
}

/// Stops the bundled server and frees its memory. Emits `TextServerState`.
#[tauri::command]
#[specta::specta]
pub async fn stop_text_server() -> ApiResult<()> {
    blocking(|| {
        shutdown();
        Ok(())
    })
    .await
}

/// Sends one short fixed request to the chosen source and returns the answer
/// and the time it took. `NoTextModel`; `Network`; `Busy` when a job holds
/// the model.
#[tauri::command]
#[specta::specta]
pub async fn test_text_model(app: AppHandle) -> ApiResult<TextModelTest> {
    blocking(move || {
        let settings = get_settings(&app);
        let started = Instant::now();
        let answer = ask_with(&settings, TRIAL_INSTRUCTIONS, TRIAL_TEXT, |i, t| {
            let (layout, model) = local_target(&app, &settings)?;
            server(&app).try_with(&layout, &model, &|base| client::local_chat(base, i, t))
        })?;
        Ok(TextModelTest {
            answer,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    })
    .await
}

/// Seam for workstreams D, P and L, not a command: one answer of the chosen
/// text model, `<think>` blocks removed. Blocks; call it from a thread of its
/// own. Starts the local server when needed. `NoTextModel`, `Network`,
/// `Cancelled`.
pub fn ask(app: &tauri::AppHandle, instructions: &str, text: &str) -> ApiResult<String> {
    let settings = get_settings(app);
    ask_with(&settings, instructions, text, |instructions, text| {
        let (layout, model) = local_target(app, &settings)?;
        server(app).with(&layout, &model, &|base| {
            client::local_chat(base, instructions, text)
        })
    })
}

/// `ask` on given settings, with the local source as a function: the text
/// cut at `input_limit` on the end of a word (`Traitements.demander`), sent
/// to the source the settings choose, the thinking removed.
pub(crate) fn ask_with(
    settings: &AppSettings,
    instructions: &str,
    text: &str,
    local: impl FnOnce(&str, &str) -> ApiResult<String>,
) -> ApiResult<String> {
    let Some(text) = summary::chunks(text, input_limit(settings))
        .into_iter()
        .next()
    else {
        return Err(ApiError::new(
            ApiErrorCode::InvalidInput,
            "nothing to process: no speech recognized",
        ));
    };
    let config = &settings.klythi.text_model;
    let answer = match config.source {
        TextModelSource::Local => local(instructions, &text)?,
        TextModelSource::Ollama => client::ollama_chat(
            &config.ollama_url,
            &config.ollama_model,
            instructions,
            &text,
        )
        .map_err(|e| match e.code {
            ApiErrorCode::InvalidInput => ApiError::new(ApiErrorCode::NoTextModel, e.message),
            _ => e,
        })?,
        TextModelSource::Apple => apple_answer(instructions, &text)?,
    };
    Ok(strip_thinking(&answer).to_string())
}

/// One answer of Apple Intelligence. `NoTextModel` when it cannot answer
/// (turned off, model not ready, older macOS), `Internal` with the reason
/// macOS gave otherwise (a refused request, a text too long).
fn apple_answer(instructions: &str, text: &str) -> ApiResult<String> {
    if let Some(problem) = apple_problem() {
        return Err(ApiError::new(
            ApiErrorCode::NoTextModel,
            format!("Apple Intelligence cannot answer: {problem:?}"),
        ));
    }
    crate::native_models::text_respond(instructions, text).map_err(|reason| {
        if reason == "unavailable" {
            ApiError::new(
                ApiErrorCode::NoTextModel,
                "Apple Intelligence is not available",
            )
        } else {
            ApiError::new(
                ApiErrorCode::Internal,
                format!("Apple Intelligence: {reason}"),
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use klythi_core::text_models::VOICE_MODELS;

    #[test]
    fn the_contract_catalogs_are_klythi_cores() {
        // Labels are the contract's own (English for the voice models).
        let key = |m: &Model| (m.id, m.repo, m.bytes, m.sha256);
        let contract = |c: &[(&'static str, &str, &'static str, u64, &'static str)]| {
            c.iter()
                .map(|(id, _, repo, bytes, sha)| (*id, *repo, *bytes, *sha))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            CATALOG.iter().map(key).collect::<Vec<_>>(),
            contract(LOCAL_CATALOG)
        );
        assert_eq!(
            VOICE_MODELS.iter().map(key).collect::<Vec<_>>(),
            contract(super::super::aux_models::AUX_CATALOG)
        );
        assert_eq!(CATALOG[0].id, DEFAULT_LOCAL_MODEL);
    }

    #[test]
    fn a_local_choice_is_a_catalog_file_or_an_absolute_path() {
        let models = Path::new("/data/modeles");
        assert_eq!(
            local_model_path(" Qwen3-1.7B-Q4_K_M.gguf ", models),
            Some(models.join("Qwen3-1.7B-Q4_K_M.gguf"))
        );
        let own = std::env::temp_dir().join("own.gguf");
        assert_eq!(local_model_path(&own.to_string_lossy(), models), Some(own));
        assert_eq!(local_model_path("", models), None);
        assert_eq!(local_model_path("unknown.gguf", models), None);
        assert_eq!(local_model_path("../escape.gguf", models), None);
    }

    fn settings(source: TextModelSource) -> AppSettings {
        let mut settings = AppSettings::default();
        settings.klythi.text_model.source = source;
        settings
    }

    #[test]
    fn each_source_reads_as_much_as_on_the_mac() {
        assert_eq!(input_limit(&settings(TextModelSource::Local)), 12_000);
        assert_eq!(input_limit(&settings(TextModelSource::Ollama)), 40_000);
        assert_eq!(input_limit(&settings(TextModelSource::Apple)), 8_000);
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    #[test]
    fn apple_intelligence_is_a_problem_and_no_answer_off_the_mac() {
        assert_eq!(
            apple_problem(),
            Some(TextModelProblem::AppleNeedsNewerMacos)
        );
        let err = ask_with(&settings(TextModelSource::Apple), "i", "texte", |_, _| {
            unreachable!("the local source is not asked")
        })
        .unwrap_err();
        assert_eq!(err.code, ApiErrorCode::NoTextModel);
    }

    #[test]
    fn the_local_source_gets_the_text_cut_and_gives_it_back_without_thinking() {
        let long = "mot ".repeat(5_000);
        let answer = ask_with(
            &settings(TextModelSource::Local),
            "Sum up.",
            &long,
            |i, t| {
                assert_eq!(i, "Sum up.");
                assert!(
                    t.chars().count() <= 12_000 && t.ends_with("mot"),
                    "cut on a word"
                );
                Ok("<think>hm</think>  Short. ".into())
            },
        )
        .unwrap();
        assert_eq!(answer, "Short.");

        let error = ask_with(
            &settings(TextModelSource::Local),
            "Sum up.",
            "  ",
            |_, _| panic!("nothing to send"),
        )
        .unwrap_err();
        assert_eq!(error.code, ApiErrorCode::InvalidInput);
    }

    #[test]
    fn a_source_that_is_not_set_up_has_no_text_model() {
        let mut ollama = settings(TextModelSource::Ollama);
        let error = ask_with(&ollama, "i", "t", |_, _| panic!("not local")).unwrap_err();
        assert_eq!(error.code, ApiErrorCode::NoTextModel);
        ollama.klythi.text_model.ollama_model = "a-model".into();
        ollama.klythi.text_model.ollama_url = "ftp://elsewhere".into();
        let error = ask_with(&ollama, "i", "t", |_, _| panic!("not local")).unwrap_err();
        assert_eq!(error.code, ApiErrorCode::NoTextModel);
    }

    #[test]
    fn the_problem_names_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout {
            engines: dir.path().join("llama"),
            data: dir.path().to_path_buf(),
        };
        let models = dir.path().join("modeles");
        const MAC: &[&str] = &["macos-arm64"];
        let mut local = settings(TextModelSource::Local);
        assert_eq!(
            problem(&local, &layout, &models, MAC),
            Some(TextModelProblem::ToolMissing)
        );
        let exe = layout.executable("macos-arm64");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(
            problem(&local, &layout, &models, MAC),
            Some(TextModelProblem::NotDownloaded)
        );
        local.klythi.text_model.local_model = String::new();
        assert_eq!(
            problem(&local, &layout, &models, MAC),
            Some(TextModelProblem::NoLocalModel)
        );
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join(DEFAULT_LOCAL_MODEL), b"GGUF").unwrap();
        local.klythi.text_model.local_model = DEFAULT_LOCAL_MODEL.into();
        assert_eq!(problem(&local, &layout, &models, MAC), None);

        let mut ollama = settings(TextModelSource::Ollama);
        assert_eq!(
            problem(&ollama, &layout, &models, MAC),
            Some(TextModelProblem::NoOllamaModel)
        );
        ollama.klythi.text_model.ollama_model = "a-model".into();
        ollama.klythi.text_model.ollama_url = "ftp://elsewhere".into();
        assert_eq!(
            problem(&ollama, &layout, &models, MAC),
            Some(TextModelProblem::BadOllamaUrl)
        );
    }

    #[test]
    fn a_store_that_still_names_the_online_source_reads_as_local() {
        let read = |name: &str| serde_json::from_value::<TextModelSource>(serde_json::json!(name));
        assert_eq!(read("remote").unwrap(), TextModelSource::Local);
        assert_eq!(read("local").unwrap(), TextModelSource::Local);
        assert_eq!(read("ollama").unwrap(), TextModelSource::Ollama);
        assert_eq!(read("apple").unwrap(), TextModelSource::Apple);
        assert!(read("elsewhere").is_err());
    }
}
