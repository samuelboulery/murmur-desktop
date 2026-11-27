//! Downloads of the text models and the voice models: Handy's resumable
//! downloader into `<id>.part`, then the Mac's checks (size, magic, sha256:
//! `MoteurLocal.telecharger`, MoteurLocal.swift), and only then the file
//! takes its name. A file that fails a check is removed and the error said.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use hf_hub::api::tokio::CancellationToken;
use log::{error, info, warn};
use murmur_core::text_models::{Model, HASH_BLOCK};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_specta::Event;

use crate::api::text_model::{DownloadStatus, ModelDownload, ModelFamily};
use crate::api::{ApiError, ApiErrorCode, ApiResult};
use crate::managers::model::download::{HttpDownloadEvent, HttpDownloadOutcome};
use crate::managers::model::ModelManager;

/// The downloads under way, by model id.
fn active() -> MutexGuard<'static, HashMap<String, CancellationToken>> {
    static ACTIVE: OnceLock<Mutex<HashMap<String, CancellationToken>>> = OnceLock::new();
    ACTIVE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_downloading(id: &str) -> bool {
    active().contains_key(id)
}

/// The file is there at its full size (`MoteurLocal.installe`).
pub fn installed(model: &Model, dir: &Path) -> bool {
    fs::metadata(dir.join(model.id)).is_ok_and(|m| m.len() == model.bytes)
}

fn partial_path(model: &Model, dir: &Path) -> PathBuf {
    dir.join(format!("{}.part", model.id))
}

/// sha256 of a file, read by blocks (`MoteurLocal.empreinte`).
fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut block = vec![0u8; HASH_BLOCK];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        hasher.update(&block[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// How a download ended when it did not fail.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    Installed,
    Cancelled,
}

/// Downloads `model` from `url` into `dir`, checks it and installs it. A
/// cancel removes the partial file; a network failure keeps it to resume.
pub async fn fetch(
    model: &'static Model,
    url: &str,
    dir: &Path,
    cancel: &CancellationToken,
    emit: &(dyn Fn(DownloadStatus) + Send + Sync),
) -> Result<Fetched, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let partial = partial_path(model, dir);
    let outcome = ModelManager::download_http_resumable_with_events(
        model.id,
        url,
        &partial,
        Some(model.bytes),
        // The hash is checked below, by murmur-core's rules.
        None,
        cancel,
        &|event| {
            if let HttpDownloadEvent::Progress(progress) = event {
                emit(DownloadStatus::Downloading {
                    downloaded_bytes: progress.downloaded,
                    total_bytes: progress.total,
                });
            }
        },
    )
    .await
    .map_err(|e| format!("download of {} failed: {e}", model.label))?;
    if matches!(outcome, HttpDownloadOutcome::Cancelled) {
        let _ = fs::remove_file(&partial);
        return Ok(Fetched::Cancelled);
    }

    emit(DownloadStatus::Verifying);
    let checked = partial.clone();
    let verdict = tokio::task::spawn_blocking(move || {
        let hash = sha256_of(&checked).map_err(|e| format!("{}: {e}", checked.display()))?;
        model.validate(&checked, &hash).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("the check of {} stopped: {e}", model.label))
    .and_then(|checked| checked);
    if let Err(message) = verdict {
        let _ = fs::remove_file(&partial);
        return Err(message);
    }
    let target = dir.join(model.id);
    fs::rename(&partial, &target).map_err(|e| {
        let _ = fs::remove_file(&partial);
        format!("{} could not be installed: {e}", target.display())
    })?;
    info!(
        "{} installed ({} bytes, sha256 checked)",
        model.id, model.bytes
    );
    Ok(Fetched::Installed)
}

fn emit(app: &AppHandle, family: ModelFamily, model_id: &str, status: DownloadStatus) {
    let event = ModelDownload {
        family,
        model_id: model_id.to_string(),
        status,
    };
    if let Err(e) = event.emit(app) {
        warn!("ModelDownload could not be sent: {e}");
    }
}

/// Starts downloading `model` into `dir` and returns at once. `Busy` when
/// it is already downloading.
pub fn start(
    app: &AppHandle,
    family: ModelFamily,
    model: &'static Model,
    dir: PathBuf,
) -> ApiResult<()> {
    let cancel = CancellationToken::new();
    {
        let mut active = active();
        if active.contains_key(model.id) {
            return Err(ApiError::new(
                ApiErrorCode::Busy,
                format!("{} is already downloading", model.label),
            ));
        }
        active.insert(model.id.to_string(), cancel.clone());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let report = |status| emit(&app, family, model.id, status);
        let status = match fetch(model, &model.url(), &dir, &cancel, &report).await {
            Ok(Fetched::Installed) => DownloadStatus::Done,
            Ok(Fetched::Cancelled) => DownloadStatus::Cancelled,
            Err(message) => {
                error!("{message}");
                DownloadStatus::Failed { message }
            }
        };
        active().remove(model.id);
        report(status);
    });
    Ok(())
}

/// Cancels the download of `id`. False when it is not downloading.
pub fn cancel(id: &str) -> bool {
    match active().get(id) {
        Some(token) => {
            token.cancel();
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::Arc;

    const BODY: &[u8] = b"GGUF a tiny model for tests";

    fn model(sha256: &str) -> &'static Model {
        Box::leak(Box::new(Model {
            id: "tiny-test.gguf",
            label: "Tiny",
            repo: "nobody/nothing",
            bytes: BODY.len() as u64,
            sha256: Box::leak(sha256.to_string().into_boxed_str()),
            magic: "GGUF",
        }))
    }

    /// Serves `BODY` to every GET, once per connection.
    fn serve() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/tiny-test.gguf", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                let stream = reader.get_mut();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    BODY.len()
                )
                .unwrap();
                stream.write_all(BODY).unwrap();
            }
        });
        url
    }

    fn run(
        model: &'static Model,
        url: &str,
        dir: &Path,
    ) -> (Result<Fetched, String>, Vec<DownloadStatus>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let result = tauri::async_runtime::block_on(fetch(
            model,
            url,
            dir,
            &CancellationToken::new(),
            &move |status| sink.lock().unwrap().push(status),
        ));
        let seen = seen.lock().unwrap().clone();
        (result, seen)
    }

    #[test]
    fn a_good_file_is_installed_under_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let hash = format!("{:x}", Sha256::digest(BODY));
        let model = model(&hash);
        let (result, seen) = run(model, &serve(), dir.path());
        assert_eq!(result, Ok(Fetched::Installed));
        assert_eq!(fs::read(dir.path().join(model.id)).unwrap(), BODY);
        assert!(!partial_path(model, dir.path()).exists());
        assert!(installed(model, dir.path()));
        assert!(seen.contains(&DownloadStatus::Verifying));
        assert!(seen.contains(&DownloadStatus::Downloading {
            downloaded_bytes: BODY.len() as u64,
            total_bytes: BODY.len() as u64,
        }));
    }

    #[test]
    fn a_file_with_the_wrong_sha256_is_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&"0".repeat(64));
        let (result, _) = run(model, &serve(), dir.path());
        let message = result.unwrap_err();
        assert!(message.contains("Empreinte"), "{message}");
        assert!(!dir.path().join(model.id).exists());
        assert!(!partial_path(model, dir.path()).exists());
        assert!(!installed(model, dir.path()));
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&"0".repeat(64));
        let cancel = CancellationToken::new();
        cancel.cancel();
        let result =
            tauri::async_runtime::block_on(fetch(model, &serve(), dir.path(), &cancel, &|_| {}));
        assert_eq!(result, Ok(Fetched::Cancelled));
        assert!(!partial_path(model, dir.path()).exists());
    }

    #[test]
    fn only_a_download_under_way_can_be_cancelled() {
        assert!(!cancel("nothing-downloads-this.gguf"));
        assert!(!is_downloading("nothing-downloads-this.gguf"));
    }
}
