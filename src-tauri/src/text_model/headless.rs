//! `--text-model-check [model.gguf]`: starts the bundled server with the
//! chosen local model (or the one given), asks one fixed question, prints
//! one JSON object and stops the server. To check a build without a window,
//! as `meetings::headless` does for the meetings. Exit code: 0 ok, 1
//! failure, 2 bad input.

use std::path::Path;
use std::time::Instant;

use serde_json::json;
use tauri::AppHandle;

use super::client;
use crate::api::text_model;
use crate::settings::get_settings;

const INSTRUCTIONS: &str = "Answer in one short sentence.";
const QUESTION: &str = "What colour is a clear daytime sky?";
/// The answer is never printed whole.
const ANSWER_HEAD: usize = 80;

pub fn check(app: &AppHandle, model: Option<&Path>) -> i32 {
    let settings = get_settings(app);
    let target = match model {
        Some(path) => text_model::layout(app).map(|layout| (layout, path.to_path_buf())),
        None => text_model::local_target(app, &settings),
    };
    let (layout, model) = match target {
        Ok(target) => target,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    if !model.is_file() {
        eprintln!("error: no model file at {}", model.display());
        return 2;
    }

    let server = text_model::server(app);
    let started = Instant::now();
    let result = server.with(&layout, &model, &|base| {
        let load_ms = started.elapsed().as_millis();
        let asked = Instant::now();
        let answer = client::local_chat(base, INSTRUCTIONS, QUESTION)?;
        Ok((load_ms, answer, asked.elapsed().as_millis()))
    });
    let variant = server.variant();
    server.stop();

    match result {
        Ok((load_ms, answer, answer_ms)) => {
            println!(
                "{}",
                json!({
                    "engine_variant": variant,
                    "model": model.file_name().map(|n| n.to_string_lossy()),
                    "load_ms": load_ms,
                    "answer_chars": answer.chars().count(),
                    "answer_ms": answer_ms,
                    "answer_start": answer.chars().take(ANSWER_HEAD).collect::<String>(),
                })
            );
            if answer.is_empty() {
                eprintln!("error: the text engine answered nothing");
                return 1;
            }
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}
