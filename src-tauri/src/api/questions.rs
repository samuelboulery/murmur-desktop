//! What the text model does with a meeting for `api::voices` (workstream P2):
//! the summary templates, the title, a question on one project and a
//! question to all the meetings (`Traitements.swift`, `Reunions.swift`).
//!
//! Every rule is the core's (`murmur_core::summary`, `murmur_core::questions`).
//! The functions here take the library and the model as arguments, so a
//! test swaps the model for a closure.

use std::sync::Arc;

use murmur_core::library::Library;
use murmur_core::summary::{self, SummaryError, Template};
use murmur_core::text_models::strip_thinking;
use murmur_core::Project;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::voices::SummaryTemplate;
use super::{text_model, ApiError, ApiErrorCode, ApiResult};
use crate::meetings::{MeetingManager, MeetingStep};
use crate::settings::get_settings;

fn manager(app: &AppHandle) -> Arc<MeetingManager> {
    app.state::<Arc<MeetingManager>>().inner().clone()
}

/// An id is a UUID, never a path.
fn parse_id(id: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(id).map_err(|_| {
        ApiError::new(
            ApiErrorCode::InvalidInput,
            format!("Not a project id: {id}"),
        )
    })
}

/// A copy of the project, so the library's lock is not held while the model
/// answers (a minute, on a long meeting).
fn project_of(library: &Library, id: Uuid) -> ApiResult<Project> {
    library.get(id).cloned().ok_or_else(|| {
        ApiError::new(
            ApiErrorCode::NotFound,
            format!("No project {id} in the library"),
        )
    })
}

/// `NoTextModel` when the chosen source cannot answer, `Busy` while a report
/// is being written (the model is taken by a job).
fn ensure_model_free(app: &AppHandle) -> ApiResult<()> {
    if !text_model::usable(app) {
        return Err(ApiError::new(
            ApiErrorCode::NoTextModel,
            "no usable text model",
        ));
    }
    let writing = manager(app)
        .state()
        .jobs
        .iter()
        .any(|job| matches!(job.step, MeetingStep::Summarizing { .. }));
    if writing {
        return Err(ApiError::new(
            ApiErrorCode::Busy,
            "the text model is writing a report",
        ));
    }
    Ok(())
}

/// Runs `work` on a thread of its own: the model blocks, the main thread of
/// Tauri must not.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| ApiError::new(ApiErrorCode::Internal, format!("the task stopped: {e}")))?
}

fn title_error(error: SummaryError<ApiError>) -> ApiError {
    match error {
        SummaryError::Ask(e) => e,
        SummaryError::NothingToProcess => {
            ApiError::new(ApiErrorCode::InvalidInput, "nothing to process")
        }
    }
}

/// The model's title for the project (`Resume.titre`), never empty.
fn propose_title(
    project: &Project,
    limit: usize,
    ask: impl Fn(&str, &str) -> ApiResult<String>,
) -> ApiResult<String> {
    // `ask` already strips the thinking; stripping twice is harmless and keeps
    // this function right whatever model closure it is given.
    let title = summary::title(&project.segments, &project.language, limit, |i, t| {
        ask(i, t).map(|a| strip_thinking(&a).to_string())
    })
    .map_err(title_error)?;
    if title.is_empty() {
        return Err(ApiError::new(
            ApiErrorCode::Internal,
            "the model gave no usable title",
        ));
    }
    Ok(title)
}

/// Asks the model for a title and renames the project. The library is
/// locked for the copy and for the write only.
pub fn title_meeting(app: &AppHandle, id: &str) -> ApiResult<String> {
    let id = parse_id(id)?;
    let meetings = manager(app);
    let project = project_of(&meetings.library(), id)?;
    ensure_model_free(app)?;
    let limit = text_model::input_limit(&get_settings(app));
    let title = propose_title(&project, limit, |i, t| text_model::ask(app, i, t))?;
    let renamed = meetings.library().rename(id, &title).map_err(|e| {
        log::error!("renaming {id} failed: {e}");
        ApiError::new(ApiErrorCode::Io, e.to_string())
    })?;
    if renamed {
        meetings.touch_library();
    }
    Ok(title)
}

pub async fn title_meeting_async(app: AppHandle, id: String) -> ApiResult<String> {
    blocking(move || title_meeting(&app, &id)).await
}


/// The six templates of the Mac, in the order of its menus.
pub fn templates() -> Vec<SummaryTemplate> {
    Template::ALL
        .into_iter()
        .map(|t| SummaryTemplate {
            id: t.as_str().to_string(),
            name: t.name().to_string(),
            parts: t.parts().iter().map(|p| p.to_string()).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use murmur_core::Segment;
    use std::cell::RefCell;

    fn project(text: &str) -> Project {
        let at = Utc.with_ymd_and_hms(2026, 11, 20, 9, 0, 0).unwrap();
        let mut p = Project::new("Réunion du 20 novembre", "fr", at);
        p.segments = vec![Segment::new(text, 0, 900)];
        p
    }

    #[test]
    fn the_title_is_cleaned_from_the_answer() {
        let sent = RefCell::new(String::new());
        let title = propose_title(&project("On parle du devis."), 12_000, |i, t| {
            *sent.borrow_mut() = format!("{i}|{t}");
            Ok("<think>hm</think>\n« Devis du site. »\nUne seconde ligne".into())
        })
        .unwrap();
        assert_eq!(title, "Devis du site");
        assert!(sent.borrow().contains("On parle du devis."));
        assert!(sent.borrow().contains("français"));
    }

    #[test]
    fn a_title_is_cut_at_80_characters_on_a_word() {
        let long = "mot ".repeat(40);
        let title = propose_title(&project("Texte."), 12_000, |_, _| Ok(long.clone())).unwrap();
        assert!(title.chars().count() <= 80 && !title.ends_with(' '));
    }

    #[test]
    fn an_empty_answer_or_an_empty_text_is_an_error_not_a_blank_title() {
        let empty = propose_title(&project("Texte."), 12_000, |_, _| Ok("  \"\" ".into()));
        assert_eq!(empty.unwrap_err().code, ApiErrorCode::Internal);
        let silent = propose_title(&project(""), 12_000, |_, _| Ok("Titre".into()));
        assert_eq!(silent.unwrap_err().code, ApiErrorCode::InvalidInput);
    }

    #[test]
    fn a_failing_model_keeps_its_error() {
        let failed = propose_title(&project("Texte."), 12_000, |_, _| {
            Err(ApiError::new(ApiErrorCode::Network, "unreachable"))
        });
        assert_eq!(failed.unwrap_err().code, ApiErrorCode::Network);
    }

    #[test]
    fn an_id_that_is_not_a_uuid_is_refused() {
        assert_eq!(
            parse_id("../x").unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
    }

    #[test]
    fn the_six_templates_come_in_the_order_of_the_menus() {
        let all = templates();
        let ids: Vec<&str> = all.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "general",
                "decisions",
                "equipe",
                "entretien",
                "cours",
                "perso"
            ]
        );
        assert_eq!(all[1].name, "Compte rendu et actions");
        assert_eq!(
            all[1].parts,
            ["En bref", "Sujets abordés", "Décisions", "Actions"]
        );
        assert!(all[0].parts.is_empty() && all[5].parts.is_empty());
    }
}
