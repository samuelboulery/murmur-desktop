// Filled by workstream T (text model: llama-server, catalog, downloads).

//! The two voice models `murmur-voix` needs: one finds who speaks when
//! (segmentation), the other computes a voiceprint (embedding). Downloaded to
//! `MODELS_DIR`, with the same check and the same `ModelDownload` event
//! (`family: voice`) as the text models.

use serde::{Deserialize, Serialize};
use specta::Type;

use super::{not_implemented, ApiResult};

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
pub fn list_aux_models() -> ApiResult<Vec<AuxModel>> {
    Err(not_implemented("list_aux_models"))
}

/// Starts downloading every voice model that is missing and returns at once;
/// progress arrives as `ModelDownload`. Nothing to do when both are there.
#[tauri::command]
#[specta::specta]
pub fn download_aux_models() -> ApiResult<()> {
    Err(not_implemented("download_aux_models"))
}

/// Cancels the voice models' downloads and removes the partial files. Emits
/// `ModelDownload` (`Cancelled`) for each.
#[tauri::command]
#[specta::specta]
pub fn cancel_aux_models_download() -> ApiResult<()> {
    Err(not_implemented("cancel_aux_models_download"))
}

/// Deletes both voice models. `Busy` while voices are being separated.
#[tauri::command]
#[specta::specta]
pub fn delete_aux_models() -> ApiResult<()> {
    Err(not_implemented("delete_aux_models"))
}
