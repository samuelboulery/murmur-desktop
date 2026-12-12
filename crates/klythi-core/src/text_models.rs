//! The text models of the Mac app: the catalog of downloadable GGUF files
//! and the two voice models, the checks a downloaded file must pass before
//! it is installed, and how much text each engine reads at once. Ported
//! from `MoteurLocal.swift`, `Locuteurs.swift` and `ModeleTexte.swift`.
//!
//! No network and no hashing here: the caller downloads, hashes the file by
//! blocks and hands the hash over.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::summary::{LIMIT_APPLE, LIMIT_LOCAL, LIMIT_OLLAMA};
use crate::text::prefix;

/// A downloadable model (`MoteurLocal.Modele`). Public Hugging Face
/// repositories: no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    /// File name, which is also the key kept in the preferences.
    pub id: &'static str,
    pub label: &'static str,
    /// Hugging Face repository, "owner/name".
    pub repo: &'static str,
    /// Exact size of the file.
    pub bytes: u64,
    /// Expected sha256, in lowercase hexadecimal (the LFS "oid" of the repository).
    pub sha256: &'static str,
    /// First bytes of the file: "GGUF" for a text model, 0x08 for an ONNX
    /// model (a protobuf that starts with field 1).
    pub magic: &'static str,
}

/// Text models of the embedded engine (`MoteurLocal.catalogue`), the
/// default one first.
pub const CATALOG: [Model; 3] = [
    Model {
        id: "gemma-4-E2B-it-Q4_0.gguf",
        label: "Gemma 4 E2B",
        repo: "ggml-org/gemma-4-E2B-it-GGUF",
        bytes: 2_841_481_184,
        sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
        magic: "GGUF",
    },
    Model {
        id: "Qwen3-1.7B-Q4_K_M.gguf",
        label: "Qwen3 1,7B",
        repo: "ggml-org/Qwen3-1.7B-GGUF",
        bytes: 1_282_439_264,
        sha256: "d2387ca2dbfee2ffabce7120d3770dadca0b293052bc2f0e138fdc940d9bc7b5",
        magic: "GGUF",
    },
    Model {
        id: "gemma-4-E4B-it-Q4_0.gguf",
        label: "Gemma 4 E4B",
        repo: "ggml-org/gemma-4-E4B-it-GGUF",
        bytes: 4_590_807_392,
        sha256: "a555b900214b477d8880e7832e0b8925e139b0159640036b09fe472b6f2097f2",
        magic: "GGUF",
    },
];

/// Voice models of the meetings (`Locuteurs.modeles`): the pyannote 3.0
/// segmentation (where someone speaks, and how many at once), then the CAM++
/// voice print.
pub const VOICE_MODELS: [Model; 2] = [
    Model {
        id: "model.onnx",
        label: "Segmentation des voix (pyannote 3.0)",
        repo: "csukuangfj/sherpa-onnx-pyannote-segmentation-3-0",
        bytes: 5_992_913,
        sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
        magic: "\u{08}",
    },
    Model {
        id: "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
        label: "Empreinte des voix (CAM++)",
        repo: "csukuangfj/speaker-embedding-models",
        bytes: 29_596_979,
        sha256: "98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5",
        magic: "\u{08}",
    },
];

/// Block size the Mac hashes a file with (`MoteurLocal.empreinte`): a model
/// of 4 GB does not fit in memory.
pub const HASH_BLOCK: usize = 4 << 20;

/// Why a downloaded file is thrown away, with the messages of
/// `MoteurLocal.telecharger`.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("Téléchargement de {label} incomplet : {received} octets reçus sur {expected} attendus. Réessayez.")]
    Incomplete {
        label: &'static str,
        received: u64,
        expected: u64,
    },
    #[error("Le fichier reçu pour {label} n'est pas un modèle (il ne commence pas par « {magic} »). Réessayez.")]
    NotAModel {
        label: &'static str,
        magic: &'static str,
    },
    #[error("Empreinte de {label} inattendue ({seen}… au lieu de {expected}…) : fichier jeté, rien n'a été installé.")]
    WrongHash {
        label: &'static str,
        /// First 12 characters of the hash of the file.
        seen: String,
        /// First 12 characters of the expected hash.
        expected: String,
    },
    #[error("{label} : fichier illisible : {source}")]
    Unreadable {
        label: &'static str,
        source: io::Error,
    },
}

impl Model {
    /// Where the file is downloaded from (`Modele.url`).
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/main/{}",
            self.repo, self.id
        )
    }

    /// The model of a catalog with this file name.
    pub fn find(id: &str) -> Option<&'static Model> {
        CATALOG.iter().chain(&VOICE_MODELS).find(|m| m.id == id)
    }

    /// True when `head`, the first bytes of a file, starts with the magic.
    pub fn has_magic(&self, head: &[u8]) -> bool {
        head.starts_with(self.magic.as_bytes())
    }

    /// The cheap checks, in the order of the Mac: exact size, then magic.
    /// To run before hashing gigabytes.
    pub fn check_head(&self, size: u64, head: &[u8]) -> Result<(), ModelError> {
        if size != self.bytes {
            return Err(ModelError::Incomplete {
                label: self.label,
                received: size,
                expected: self.bytes,
            });
        }
        if !self.has_magic(head) {
            return Err(ModelError::NotAModel {
                label: self.label,
                magic: self.magic,
            });
        }
        Ok(())
    }

    /// `check_head` on a file: its size and its first bytes are read here.
    pub fn check_file(&self, path: &Path) -> Result<(), ModelError> {
        let unreadable = |source| ModelError::Unreadable {
            label: self.label,
            source,
        };
        let mut file = File::open(path).map_err(unreadable)?;
        let size = file.metadata().map_err(unreadable)?.len();
        let mut head = Vec::with_capacity(self.magic.len());
        file.by_ref()
            .take(self.magic.len() as u64)
            .read_to_end(&mut head)
            .map_err(unreadable)?;
        self.check_head(size, &head)
    }

    /// The last check: the sha256 of the whole file, computed by the caller
    /// (by blocks of `HASH_BLOCK`), in hexadecimal of either case.
    pub fn check_sha256(&self, hash: &str) -> Result<(), ModelError> {
        if hash.eq_ignore_ascii_case(self.sha256) {
            return Ok(());
        }
        Err(ModelError::WrongHash {
            label: self.label,
            seen: prefix(hash, 12).to_string(),
            expected: prefix(self.sha256, 12).to_string(),
        })
    }

    /// Everything a downloaded file must pass before it is installed: size,
    /// magic, then the sha256 computed by the caller.
    pub fn validate(&self, path: &Path, hash: &str) -> Result<(), ModelError> {
        self.check_file(path)?;
        self.check_sha256(hash)
    }
}

/// Engine of the text model (`PreferencesModele.Moteur`), with the raw
/// values of the Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Engine {
    /// The model of Apple Intelligence: on the Mac only.
    #[serde(rename = "apple")]
    Apple,
    /// A GGUF of the catalog served by the embedded llama-server.
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "ollama")]
    Ollama,
}

impl Engine {
    /// Characters the engine reads at once (`Resume.plafond`): 8 000 for
    /// Apple, 12 000 for the embedded engine, 40 000 for Ollama.
    ///
    /// A longer text is cut by `summary::text` where one call must do (a
    /// dictation mode, a title, tags: cut on the end of a word, the rest is
    /// dropped) or by `summary::chunks` where the whole length counts (a
    /// summary, a question).
    pub fn limit(self) -> usize {
        match self {
            Engine::Apple => LIMIT_APPLE,
            Engine::Local => LIMIT_LOCAL,
            Engine::Ollama => LIMIT_OLLAMA,
        }
    }
}

/// Window of the embedded server, in tokens (`MoteurLocal.fenetre`).
/// `LIMIT_LOCAL` cuts the text well before.
pub const CONTEXT_TOKENS: u32 = 8_192;
/// Temperature of the embedded engine (`MoteurLocal.repondre`).
pub const TEMPERATURE: f64 = 0.3;

/// The answer of a model as the engines of the Mac hand it over: without
/// a leading `<think>...</think>` block, closed or not, and trimmed
/// (`Ollama.sansReflexion`, then the trimming of `repondre`). Models that
/// "think" (Qwen3, DeepSeek-R1) write their reasoning between these tags.
pub fn strip_thinking(answer: &str) -> &str {
    const OPEN: &str = "<think>";
    const CLOSE: &str = "</think>";
    let clean = answer.trim();
    // ASCII lowering keeps the byte offsets of `clean`.
    let lower = clean.to_ascii_lowercase();
    if !lower.starts_with(OPEN) {
        return clean;
    }
    match lower.find(CLOSE) {
        Some(end) => clean[end + CLOSE.len()..].trim(),
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::io::Write;

    /// The catalog cases of `MoteurLocal.verifier`.
    #[test]
    fn catalog_is_complete() {
        let ids: HashSet<&str> = CATALOG.iter().chain(&VOICE_MODELS).map(|m| m.id).collect();
        assert_eq!(ids.len(), CATALOG.len() + VOICE_MODELS.len());
        for model in CATALOG.iter().chain(&VOICE_MODELS) {
            assert_eq!(model.sha256.len(), 64, "{}", model.id);
            assert!(model
                .sha256
                .chars()
                .all(|c| matches!(c, '0'..='9' | 'a'..='f')));
            assert!(model.bytes > 0);
            assert!(model.url().starts_with("https://huggingface.co/"));
        }
        assert!(CATALOG.iter().all(|m| m.magic == "GGUF"));
        assert!(VOICE_MODELS.iter().all(|m| m.magic.as_bytes() == [0x08]));
        assert_eq!(Model::find("Qwen3-1.7B-Q4_K_M.gguf"), Some(&CATALOG[1]));
        assert_eq!(Model::find("model.onnx"), Some(&VOICE_MODELS[0]));
        assert_eq!(Model::find("modele-inconnu.gguf"), None);
    }

    #[test]
    fn download_url() {
        assert_eq!(
            CATALOG[0].url(),
            "https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_0.gguf"
        );
        assert_eq!(
            VOICE_MODELS[1].url(),
            "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/main/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx"
        );
    }

    fn small(magic: &'static str) -> Model {
        Model {
            id: "verif.gguf",
            label: "Essai",
            repo: "a/b",
            bytes: 11,
            sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
            magic,
        }
    }

    #[test]
    fn size_then_magic() {
        let model = small("GGUF");
        assert!(model.check_head(11, b"GGUF").is_ok());
        assert_eq!(
            model.check_head(7, b"GGUF").unwrap_err().to_string(),
            "Téléchargement de Essai incomplet : 7 octets reçus sur 11 attendus. Réessayez."
        );
        assert_eq!(
            model.check_head(11, b"PASG").unwrap_err().to_string(),
            "Le fichier reçu pour Essai n'est pas un modèle (il ne commence pas par « GGUF »). Réessayez."
        );
        assert!(!model.has_magic(b"GG"));
        // Another magic, as for the ONNX voice models.
        assert!(small("PASGGUF").has_magic(b"PASGGUFbonjour"));
        assert!(VOICE_MODELS[0].has_magic(&[0x08, 0x07]));
    }

    #[test]
    fn sha256_from_the_caller() {
        let model = small("GGUF");
        assert!(model.check_sha256(model.sha256).is_ok());
        assert!(model.check_sha256(&model.sha256.to_uppercase()).is_ok());
        assert_eq!(
            model
                .check_sha256("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff")
                .unwrap_err()
                .to_string(),
            "Empreinte de Essai inattendue (001122334455… au lieu de 8e30dff3ac4c…) : fichier jeté, rien n'a été installé."
        );
        assert!(model.check_sha256("").is_err());
    }

    #[test]
    fn validates_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("verif.gguf");
        File::create(&path)
            .unwrap()
            .write_all(b"GGUFbonjour")
            .unwrap();
        let model = small("GGUF");
        assert!(model.check_file(&path).is_ok());
        assert!(model.validate(&path, model.sha256).is_ok());
        assert!(matches!(
            model.validate(&path, "abc"),
            Err(ModelError::WrongHash { .. })
        ));
        assert!(matches!(
            small("PASG").check_file(&path),
            Err(ModelError::NotAModel { .. })
        ));
        File::create(&path).unwrap().write_all(b"GGUF").unwrap();
        assert!(matches!(
            model.check_file(&path),
            Err(ModelError::Incomplete { received: 4, .. })
        ));
        assert!(matches!(
            model.check_file(&dir.path().join("absent.gguf")),
            Err(ModelError::Unreadable { .. })
        ));
    }

    #[test]
    fn limits_of_the_engines() {
        assert_eq!(Engine::Apple.limit(), 8_000);
        assert_eq!(Engine::Local.limit(), 12_000);
        assert_eq!(Engine::Ollama.limit(), 40_000);
        assert_eq!(serde_json::to_string(&Engine::Local).unwrap(), r#""local""#);
        assert_eq!(
            serde_json::from_str::<Engine>(r#""ollama""#).unwrap(),
            Engine::Ollama
        );
    }

    /// The cases of `Ollama.verifier`, trimmed as `repondre` hands them over.
    #[test]
    fn thinking_removed() {
        assert_eq!(strip_thinking("<think>bla</think>\nRésumé"), "Résumé");
        assert_eq!(strip_thinking("<think>sans fin"), "");
        assert_eq!(strip_thinking("Résumé <think>"), "Résumé <think>");
        assert_eq!(
            strip_thinking("<think>x</think> • Un salut. "),
            "• Un salut."
        );
        assert_eq!(strip_thinking(" <THINK>x</Think> Oui "), "Oui");
        assert_eq!(strip_thinking("  "), "");
    }
}
