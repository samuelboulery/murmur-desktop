//! HTTP to the text models on this machine: the bundled server, in the
//! OpenAI format it serves on `/v1/chat/completions`
//! (MoteurLocal.swift, `repondre`), and Ollama's own API (ModeleTexte.swift,
//! `Ollama`). Both block: call them from a thread of their own.

use std::future::Future;
use std::time::Duration;

use klythi_core::text_models::{strip_thinking, TEMPERATURE};
use serde_json::{json, Value};

use crate::api::text_model::REQUEST_TIMEOUT_SECS;
use crate::api::{ApiError, ApiErrorCode, ApiResult};

/// `Ollama.modeles`: listing the models is quick or nothing answers.
const TAGS_TIMEOUT: Duration = Duration::from_secs(15);
/// Characters of a refused request's body quoted in the error (`Ollama.appeler`).
const BODY_QUOTE: usize = 300;

fn block<F: Future>(future: F) -> F::Output {
    tauri::async_runtime::block_on(future)
}

/// The HTTP status of a GET, `None` when nothing answers.
pub fn status(url: &str, timeout: Duration) -> Option<u16> {
    block(async {
        let response = reqwest::Client::new()
            .get(url)
            .timeout(timeout)
            .send()
            .await
            .ok()?;
        Some(response.status().as_u16())
    })
}

/// An address checked as `Ollama.url` does: http or https and a host; the
/// path is replaced and the query dropped. `InvalidInput` otherwise.
pub fn service_url(address: &str, path: &str) -> ApiResult<String> {
    let invalid = || {
        ApiError::new(
            ApiErrorCode::InvalidInput,
            format!("invalid Ollama address: {address}. Expected: http://127.0.0.1:11434"),
        )
    };
    let clean = address.trim();
    let full = if clean.contains("://") {
        clean.to_string()
    } else {
        format!("http://{clean}")
    };
    let mut url = reqwest::Url::parse(&full).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(invalid());
    }
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string())
}

fn quote(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let text = text.trim();
    match text.char_indices().nth(BODY_QUOTE) {
        Some((end, _)) => text[..end].to_string(),
        None => text.to_string(),
    }
}

/// One call: the status checked, a refused connection said in words
/// (`Ollama.appeler`).
fn call(request: reqwest::RequestBuilder, who: &str, unreachable: &str) -> ApiResult<Value> {
    let result = block(async {
        let response = request.send().await?;
        let status = response.status();
        let body = response.bytes().await?;
        Ok::<_, reqwest::Error>((status, body))
    });
    let (status, body) =
        result.map_err(|e| ApiError::new(ApiErrorCode::Network, format!("{unreachable}: {e}")))?;
    if !status.is_success() {
        let quoted = quote(&body);
        let detail = if quoted.is_empty() {
            ".".to_string()
        } else {
            format!(": {quoted}")
        };
        return Err(ApiError::new(
            ApiErrorCode::Internal,
            format!(
                "{who} refused the request (code {}){detail}",
                status.as_u16()
            ),
        ));
    }
    serde_json::from_slice(&body).map_err(|e| {
        ApiError::new(
            ApiErrorCode::Internal,
            format!("unreadable answer from {who}: {e}"),
        )
    })
}

fn messages(instructions: &str, text: &str) -> Value {
    json!([
        { "role": "system", "content": instructions },
        { "role": "user", "content": text },
    ])
}

fn cleaned(answer: &str) -> String {
    strip_thinking(answer).to_string()
}

/// The request of `local_chat`. Thinking is off (`enable_thinking`, read by
/// the Qwen3 template, ignored by the others): a 1.7B model thinking before a
/// 17-word rewrite took over two minutes in the Windows ARM64 VM, past the
/// 20 s a dictation mode waits.
fn local_body(instructions: &str, text: &str) -> Value {
    json!({
        "messages": messages(instructions, text),
        "stream": false,
        "temperature": TEMPERATURE,
        "chat_template_kwargs": { "enable_thinking": false },
    })
}

/// One answer of the bundled server at `base` (MoteurLocal.swift,
/// `repondre`): no stream, temperature 0.3, no token limit, no thinking.
/// Only `content` is read: a model that thinks anyway puts it into
/// `reasoning_content` with `--jinja`.
pub fn local_chat(base: &str, instructions: &str, text: &str) -> ApiResult<String> {
    let url = format!("{base}/v1/chat/completions");
    let body = local_body(instructions, text);
    let request = reqwest::Client::new()
        .post(&url)
        .bearer_auth(super::server::api_key())
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .json(&body);
    let reply = call(
        request,
        "the text engine",
        &format!("the text engine no longer answers at {base}"),
    )?;
    let choices = reply["choices"].as_array().ok_or_else(|| {
        ApiError::new(
            ApiErrorCode::Internal,
            "unreadable answer from the text engine",
        )
    })?;
    let first = choices
        .first()
        .ok_or_else(|| ApiError::new(ApiErrorCode::Internal, "the text engine answered nothing"))?;
    let content = first["message"]["content"].as_str().ok_or_else(|| {
        ApiError::new(
            ApiErrorCode::Internal,
            "unreadable answer from the text engine",
        )
    })?;
    Ok(cleaned(content))
}

fn ollama_unreachable(address: &str) -> String {
    format!(
        "Ollama does not answer at {address}. Start it (\"ollama serve\") or fix the address in Models"
    )
}

/// One answer of an Ollama model (`POST /api/chat`, no stream).
pub fn ollama_chat(
    address: &str,
    model: &str,
    instructions: &str,
    text: &str,
) -> ApiResult<String> {
    if model.trim().is_empty() {
        return Err(ApiError::new(
            ApiErrorCode::NoTextModel,
            "no Ollama model chosen: pick one in Models",
        ));
    }
    let url = service_url(address, "/api/chat")?;
    let body = json!({
        "model": model.trim(),
        "messages": messages(instructions, text),
        "stream": false,
    });
    let request = reqwest::Client::new()
        .post(&url)
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .json(&body);
    let reply = call(request, "Ollama", &ollama_unreachable(address))?;
    let content = reply["message"]["content"]
        .as_str()
        .ok_or_else(|| ApiError::new(ApiErrorCode::Internal, "unreadable answer from Ollama"))?;
    Ok(cleaned(content))
}

/// The models installed in Ollama (`GET /api/tags`), in alphabetical order.
pub fn ollama_models(address: &str) -> ApiResult<Vec<String>> {
    let url = service_url(address, "/api/tags")?;
    let request = reqwest::Client::new().get(&url).timeout(TAGS_TIMEOUT);
    let reply = call(request, "Ollama", &ollama_unreachable(address))?;
    let models = reply["models"].as_array().ok_or_else(|| {
        ApiError::new(
            ApiErrorCode::Internal,
            "unreadable answer from Ollama on /api/tags",
        )
    })?;
    let mut names: Vec<String> = models
        .iter()
        .filter_map(|m| m["name"].as_str().map(str::to_string))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_engine_is_asked_not_to_think() {
        let body = local_body("Rewrite.", "some words");
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][1]["content"], "some words");
    }

    #[test]
    fn an_address_is_checked_as_on_the_mac() {
        assert_eq!(
            service_url("127.0.0.1:11434", "/api/tags").unwrap(),
            "http://127.0.0.1:11434/api/tags"
        );
        assert_eq!(
            service_url("http://mac.local:11434/x?y=1", "/api/chat").unwrap(),
            "http://mac.local:11434/api/chat"
        );
        for bad in ["ftp://elsewhere", "", "http://"] {
            let error = service_url(bad, "/api/tags").unwrap_err();
            assert_eq!(error.code, ApiErrorCode::InvalidInput, "{bad}");
        }
    }

    #[test]
    fn a_long_refusal_is_quoted_short() {
        let body = "é".repeat(400);
        assert_eq!(quote(body.as_bytes()).chars().count(), BODY_QUOTE);
        assert_eq!(quote(b"  boom \n"), "boom");
    }

    #[test]
    fn an_ollama_request_needs_a_model() {
        let error = ollama_chat("127.0.0.1:11434", " ", "Sum up.", "Hello.").unwrap_err();
        assert_eq!(error.code, ApiErrorCode::NoTextModel);
    }
}
