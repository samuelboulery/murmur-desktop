// Filled by workstream T (text model: llama-server, catalog, downloads).

//! The two voice models `murmur-voix` needs: one finds who speaks when
//! (segmentation), the other computes a voiceprint (embedding). Downloaded to
//! `MODELS_DIR`, with the same check and the same `ModelDownload` event
//! (`family: voice`) as the text models.

use std::sync::Arc;

use murmur_core::text_models::VOICE_MODELS;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use super::text_model::engine::download;
use super::text_model::{models_dir, ModelFamily};
use super::{ApiError, ApiErrorCode, ApiResult};
use crate::meetings::{MeetingManager, MeetingStep};

/// File name (also its id), label, Hugging Face repository, size in bytes,
/// sha256. The Mac's `Locuteurs.segmentation` and `Locuteurs.voix`.
pub const AUX_CATALOG: &[(&str, &str, &str, u64, &str)] = &[
    (
        "model.onnx",
        "Segmentation (pyannote 3.0)",
        "csukuangfj/sherpa-onnx-pyannote-segmentation-3-0",
        5_992_913,
        "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
    ),
    (
        "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
        "Voiceprint (CAM++)",
        "csukuangfj/speaker-embedding-models",
        29_596_979,
        "98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5",
    ),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AuxModel {
    /// The file name.
    pub id: String,
    pub label: String,
    pub size_bytes: u64,
    pub installed: bool,
    pub downloading: bool,
}

/// The two voice models with what is on disk.
#[tauri::command]
#[specta::specta]
pub fn list_aux_models(app: AppHandle) -> ApiResult<Vec<AuxModel>> {
    let dir = models_dir(&app)?;
    Ok(VOICE_MODELS
        .iter()
        .zip(AUX_CATALOG)
        .map(|(m, (_, label, ..))| AuxModel {
            id: m.id.to_string(),
            label: label.to_string(),
            size_bytes: m.bytes,
            installed: download::installed(m, &dir),
            downloading: download::is_downloading(m.id),
        })
        .collect())
}

/// Starts downloading every voice model that is missing and returns at once;
/// progress arrives as `ModelDownload`. Nothing to do when both are there.
#[tauri::command]
#[specta::specta]
pub fn download_aux_models(app: AppHandle) -> ApiResult<()> {
    let dir = models_dir(&app)?;
    for model in &VOICE_MODELS {
        if !download::installed(model, &dir) && !download::is_downloading(model.id) {
            download::start(&app, ModelFamily::Voice, model, dir.clone())?;
        }
    }
    Ok(())
}

/// Cancels the voice models' downloads and removes the partial files. Emits
/// `ModelDownload` (`Cancelled`) for each.
#[tauri::command]
#[specta::specta]
pub fn cancel_aux_models_download() -> ApiResult<()> {
    for model in &VOICE_MODELS {
        download::cancel(model.id);
    }
    Ok(())
}

/// True while `murmur-voix` may be reading the models.
fn separating_voices(app: &AppHandle) -> bool {
    app.try_state::<Arc<MeetingManager>>()
        .is_some_and(|meetings| {
            meetings
                .state()
                .jobs
                .iter()
                .any(|job| matches!(job.step, MeetingStep::SeparatingVoices { .. }))
        })
}

/// Deletes both voice models. `Busy` while voices are being separated.
#[tauri::command]
#[specta::specta]
pub fn delete_aux_models(app: AppHandle) -> ApiResult<()> {
    let busy = VOICE_MODELS.iter().any(|m| download::is_downloading(m.id));
    if busy || separating_voices(&app) {
        return Err(ApiError::new(
            ApiErrorCode::Busy,
            "the voice models are in use or downloading",
        ));
    }
    let dir = models_dir(&app)?;
    for model in &VOICE_MODELS {
        let path = dir.join(model.id);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(ApiError::new(
                    ApiErrorCode::Io,
                    format!("{}: {e}", path.display()),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}
