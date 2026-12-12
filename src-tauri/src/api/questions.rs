//! What the text model does with a meeting for `api::voices` (workstream P2):
//! the summary templates, the title, a question on one project and a
//! question to all the meetings (`Traitements.swift`, `Reunions.swift`).
//!
//! Every rule is the core's (`klythi_core::summary`, `klythi_core::questions`).
//! The functions here take the library and the model as arguments, so a
//! test swaps the model for a closure.

use std::sync::Arc;

use klythi_core::library::Library;
use klythi_core::questions::{self, Passage, QuestionError};
use klythi_core::summary::{self, SummaryError, Template};
use klythi_core::text_models::strip_thinking;
use klythi_core::Project;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::voices::{MeetingPassage, MeetingsAnswer, SummaryTemplate};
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

fn question_error(error: QuestionError<ApiError>) -> ApiError {
    match error {
        QuestionError::Ask(e) => e,
        QuestionError::EmptyQuestion => {
            ApiError::new(ApiErrorCode::InvalidInput, "the question is empty")
        }
        QuestionError::NothingToProcess => {
            ApiError::new(ApiErrorCode::InvalidInput, "nothing to process")
        }
    }
}

/// A question on one project, over its whole length.
fn answer_project(
    project: &Project,
    question: &str,
    limit: usize,
    ask: impl Fn(&str, &str) -> ApiResult<String>,
) -> ApiResult<String> {
    questions::answer_in_steps(
        question,
        &project.segments,
        &project.language,
        limit,
        |i, t| ask(i, t).map(|a| strip_thinking(&a).to_string()),
        |_, _| {},
    )
    .map_err(question_error)
}

pub fn ask_meeting(app: &AppHandle, id: &str, question: &str) -> ApiResult<String> {
    let id = parse_id(id)?;
    if question.trim().is_empty() {
        return Err(question_error(QuestionError::EmptyQuestion));
    }
    let project = project_of(&manager(app).library(), id)?;
    ensure_model_free(app)?;
    let limit = text_model::input_limit(&get_settings(app));
    answer_project(&project, question, limit, |i, t| text_model::ask(app, i, t))
}

fn view(number: usize, passage: &Passage) -> MeetingPassage {
    MeetingPassage {
        number: u32::try_from(number).unwrap_or(u32::MAX),
        meeting_id: passage.project.to_string(),
        title: passage.title.clone(),
        started_at: passage.date.to_rfc3339(),
        position_ms: passage.ms,
        text: passage.text.clone(),
    }
}

/// A question to every meeting: passages picked by words, one call.
fn answer_library(
    projects: &[Project],
    question: &str,
    limit: usize,
    ask: impl Fn(&str, &str) -> ApiResult<String>,
) -> ApiResult<MeetingsAnswer> {
    let (answer, passages) =
        questions::answer_meetings(question, projects, limit, &chrono::Local, |i, t| {
            ask(i, t).map(|a| strip_thinking(&a).to_string())
        })
        .map_err(question_error)?;
    Ok(MeetingsAnswer {
        answer,
        passages: passages
            .iter()
            .enumerate()
            .map(|(i, p)| view(i + 1, p))
            .collect(),
    })
}

pub fn ask_meetings(app: &AppHandle, question: &str) -> ApiResult<MeetingsAnswer> {
    if question.trim().is_empty() {
        return Err(question_error(QuestionError::EmptyQuestion));
    }
    ensure_model_free(app)?;
    let projects = manager(app).library().projects().to_vec();
    let limit = text_model::input_limit(&get_settings(app));
    answer_library(&projects, question, limit, |i, t| {
        text_model::ask(app, i, t)
    })
}

pub async fn ask_meeting_async(app: AppHandle, id: String, question: String) -> ApiResult<String> {
    blocking(move || ask_meeting(&app, &id, &question)).await
}

pub async fn ask_meetings_async(app: AppHandle, question: String) -> ApiResult<MeetingsAnswer> {
    blocking(move || ask_meetings(&app, &question)).await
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
    use klythi_core::Segment;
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

    fn meeting(title: &str, day: u32, report: &str, said: &str) -> Project {
        let at = Utc.with_ymd_and_hms(2026, 11, day, 9, 0, 0).unwrap();
        let mut p = Project::new(title, "fr", at);
        p.meeting = Some(klythi_core::MeetingInfo::new(at));
        p.summary = (!report.is_empty()).then(|| report.to_string());
        p.segments = vec![Segment::new(said, 5_000, 9_000)];
        p
    }

    #[test]
    fn a_question_on_a_project_goes_at_once_in_its_language() {
        let sent = RefCell::new(Vec::new());
        let answer = answer_project(
            &project("Le devis part lundi."),
            " Quand ? ",
            12_000,
            |i, t| {
                sent.borrow_mut().push((i.to_string(), t.to_string()));
                Ok("<think>x</think>Lundi.".into())
            },
        )
        .unwrap();
        assert_eq!(answer, "Lundi.");
        let sent = sent.borrow();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].0.contains("français") && sent[0].0.contains("Question : Quand ?"));
    }

    #[test]
    fn an_empty_question_is_refused_without_a_call() {
        let called = RefCell::new(false);
        let refused = answer_project(&project("Texte."), "   ", 12_000, |_, _| {
            *called.borrow_mut() = true;
            Ok(String::new())
        });
        assert_eq!(refused.unwrap_err().code, ApiErrorCode::InvalidInput);
        assert!(!*called.borrow());
    }

    #[test]
    fn a_long_project_is_read_in_steps_and_says_so_when_nothing_answers() {
        let mut long = project("");
        long.segments = (0..3000)
            .map(|i| Segment::new(format!("mot{i}"), i * 100, i * 100 + 90))
            .collect();
        let calls = RefCell::new(0);
        let answer = answer_project(&long, "Quel budget ?", 12_000, |_, _| {
            *calls.borrow_mut() += 1;
            Ok("RIEN".into())
        })
        .unwrap();
        assert_eq!(answer, klythi_core::questions::NO_ANSWER);
        assert!(*calls.borrow() > 1, "one call per chunk");
    }

    #[test]
    fn the_meetings_answer_cites_numbered_passages_with_their_meeting() {
        let projects = [
            meeting("Revue budget", 18, "Le budget est validé.", "Rien d'autre."),
            meeting("Point équipe", 19, "", "On parle du budget de la fête."),
            meeting("Autre sujet", 20, "", "Il pleut."),
        ];
        let answer = answer_library(&projects, "Que dit-on du budget ?", 12_000, |i, t| {
            assert!(i.contains("[2]") && t.starts_with("[1] "));
            Ok("Il est validé [1].".into())
        })
        .unwrap();
        assert_eq!(answer.answer, "Il est validé [1].");
        let numbers: Vec<u32> = answer.passages.iter().map(|p| p.number).collect();
        assert_eq!(numbers, [1, 2]);
        assert!(answer.passages.iter().all(|p| p.title != "Autre sujet"));
        let said = answer.passages.iter().find(|p| p.position_ms.is_some());
        assert_eq!(said.map(|p| p.position_ms), Some(Some(5_000)));
        assert!(answer.passages[0].started_at.starts_with("2026-11-"));
    }

    #[test]
    fn no_matching_passage_is_said_without_a_call() {
        let projects = [meeting("Revue", 18, "Le devis est validé.", "Bonjour.")];
        let answer = answer_library(&projects, "Quelle météo ?", 12_000, |_, _| {
            panic!("the model must not be asked")
        })
        .unwrap();
        assert_eq!(answer.answer, klythi_core::questions::NO_PASSAGE);
        assert!(answer.passages.is_empty());
    }

    #[test]
    fn at_most_twelve_passages_are_cited() {
        let projects: Vec<Project> = (1..=20)
            .map(|d| meeting("Revue", d, "Le budget est discuté.", "Autre chose."))
            .collect();
        let answer =
            answer_library(&projects, "budget ?", 100_000, |_, _| Ok("Oui.".into())).unwrap();
        assert_eq!(answer.passages.len(), 12);
    }

    #[test]
    fn an_empty_meetings_question_is_refused() {
        let refused = answer_library(&[], "  ", 12_000, |_, _| Ok(String::new()));
        assert_eq!(refused.unwrap_err().code, ApiErrorCode::InvalidInput);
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
