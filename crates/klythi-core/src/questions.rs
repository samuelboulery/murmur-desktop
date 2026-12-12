//! Questions asked to the text model about meetings, ported from
//! `Traitements.swift`: a free question on one transcription, over its
//! whole length, and a question to all the meetings, answered from
//! passages selected by words. The report, the title and the tags are in
//! `summary`.
//!
//! As in `summary`, the model is a closure `ask(instructions, text)` given
//! by the caller, and lengths are counted in `char`s.

use chrono::{DateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use uuid::Uuid;

use crate::export::{self, french_long_date, ExportOptions, Format};
use crate::library::{Project, Segment};
use crate::summary::{chunks, language_name};
use crate::text::{fold, prefix};

/// Word expected from a chunk that says nothing about the question.
pub const NOTHING: &str = "RIEN";
/// Answer when no chunk says anything: said by klythi, without one more call.
pub const NO_ANSWER: &str = "L'enregistrement ne dit rien là-dessus.";
/// Answer when no passage of any meeting carries a word of the question.
pub const NO_PASSAGE: &str = "Aucune réunion ne parle de cela.";
/// Characters of a passage of transcription.
pub const PASSAGE_SIZE: usize = 700;
/// Passages sent at most.
pub const MAX_PASSAGES: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionError<E> {
    #[error("Posez une question.")]
    EmptyQuestion,
    /// No text to send: nothing was recognised.
    #[error("Rien à traiter : aucune parole reconnue.")]
    NothingToProcess,
    /// The model failed, or the caller cancelled from its closure.
    #[error("{0}")]
    Ask(E),
}

fn send<E>(
    text: &str,
    instructions: &str,
    ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
) -> Result<String, QuestionError<E>> {
    if text.is_empty() {
        return Err(QuestionError::NothingToProcess);
    }
    ask(instructions, text).map_err(QuestionError::Ask)
}

fn answer_rule(language: &str) -> String {
    format!(
        "Tu réponds à une question sur la transcription d'un enregistrement audio. Réponds en {}, brièvement, d'après le texte seul. Si le texte ne dit pas la réponse, dis-le au lieu d'inventer.",
        language_name(language)
    )
}

/// Instructions of a question on a text that goes at once.
pub fn answer_instructions(language: &str, question: &str) -> String {
    format!("{}\n\nQuestion : {question}", answer_rule(language))
}

/// Instructions of the answer written from the findings of the chunks.
pub fn findings_instructions(language: &str, question: &str) -> String {
    format!(
        "{} Le texte réunit des relevés pris sur toute la durée de l'enregistrement.\n\nQuestion : {question}",
        answer_rule(language)
    )
}

/// Instructions of one chunk (`instructionsReleve`): what it says to answer
/// the question, or the single word `NOTHING`.
pub fn chunk_instructions(question: &str, language: &str, rank: usize, total: usize) -> String {
    format!(
        "Tu lis la partie {rank} sur {total} de la transcription d'un enregistrement audio. Relève en {}, en trois phrases au plus, ce que cette partie dit pour répondre à la question. Si elle n'en dit rien, réponds par le seul mot {NOTHING}.\n\nQuestion : {question}",
        language_name(language)
    )
}

/// True for "RIEN", "Rien.", "rien": an empty finding, whatever the case
/// and the punctuation (`estRien`).
pub fn is_nothing(finding: &str) -> bool {
    // Blanks and punctuation only, as on the Mac: a symbol or a letter stays.
    static EDGES: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^[\s\p{P}]+|[\s\p{P}]+$").expect("literal pattern is valid"));
    EDGES.replace_all(finding, "").to_uppercase() == NOTHING
}

/// A question on one transcription (`Resume.reponseParEtapes`): the model
/// answers from the text alone. A text that fits in `limit` goes at once.
/// Otherwise each chunk is read for what answers, then the answer is written
/// from the findings: one call per chunk, plus one. `progress` gets the rank
/// of the current call and the number of calls.
///
/// To cancel, return an error from `ask`: it comes back as
/// `QuestionError::Ask`.
pub fn answer_in_steps<E>(
    question: &str,
    segments: &[Segment],
    language: &str,
    limit: usize,
    mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    mut progress: impl FnMut(usize, usize),
) -> Result<String, QuestionError<E>> {
    let question = question.trim();
    if question.is_empty() {
        return Err(QuestionError::EmptyQuestion);
    }
    let fits = |text: &str| text.chars().count() <= limit;
    let full = export::text(segments, Format::Txt, &ExportOptions::default());
    if fits(&full) {
        return send(&full, &answer_instructions(language, question), &mut ask);
    }
    let pieces = chunks(&full, limit);
    let mut findings = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        progress(i + 1, pieces.len() + 1);
        let finding = send(
            piece,
            &chunk_instructions(question, language, i + 1, pieces.len()),
            &mut ask,
        )?;
        if !is_nothing(&finding) {
            findings.push(finding.trim().to_string());
        }
    }
    if findings.is_empty() {
        return Ok(NO_ANSWER.to_string());
    }
    progress(pieces.len() + 1, pieces.len() + 1);
    // The findings nearly always fit at once; otherwise the answer reads
    // what fits, and says so.
    let notes = findings.join("\n");
    let cut = !fits(&notes);
    let read = if cut {
        chunks(&notes, limit).into_iter().next().unwrap_or_default()
    } else {
        notes
    };
    let mut answer = send(&read, &findings_instructions(language, question), &mut ask)?;
    if cut {
        answer +=
            "\n\n(Réponse partielle : les relevés dépassent ce que le modèle local lit d'un coup.)";
    }
    Ok(answer)
}

/// A passage of a meeting kept for a question asked to all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub project: Uuid,
    pub title: String,
    pub date: DateTime<Utc>,
    /// Start of the passage in the recording; `None`: the report.
    pub ms: Option<i64>,
    pub text: String,
}

/// Words too common to search with, already without case or accents
/// (`motsOutils`).
pub const STOP_WORDS: [&str; 72] = [
    "avec", "dans", "pour", "sans", "sous", "vers", "chez", "entre", "quel", "quelle", "quels",
    "quelles", "quand", "comment", "pourquoi", "combien", "quoi", "dont", "nous", "vous", "elle",
    "elles", "leur", "leurs", "notre", "votre", "cette", "tout", "tous", "toute", "toutes", "plus",
    "moins", "mais", "donc", "alors", "comme", "aussi", "tres", "bien", "deja", "encore", "sont",
    "etait", "etaient", "avait", "avons", "avez", "etre", "avoir", "faut", "fait", "faire", "dire",
    "propos", "sujet", "reunion", "reunions", "what", "when", "with", "about", "that", "this",
    "have", "from", "which", "were", "does", "meeting", "meetings",
    // Kept last: the list of the Mac ends here.
    "",
];

fn folded_words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphabetic() && !c.is_numeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Roots searched (`racines`): the words of the question of four letters at
/// least, stop words left out, cut at two thirds (four letters at least) to
/// find "décision" with "décidé", "budgets" with "budget".
// ponytail: a root by truncation, as on the Mac, without lexicon nor
// meaning; "tarif" does not find "prix".
pub fn roots(question: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for word in folded_words(question) {
        let length = word.chars().count();
        if length < 4 || STOP_WORDS.contains(&word.as_str()) {
            continue;
        }
        let root = prefix(&word, (length * 2 / 3).max(4)).to_string();
        if !seen.contains(&root) {
            seen.push(root);
        }
    }
    seen
}

/// Number of roots of the question found at the head of a word of the text.
pub fn score<S: AsRef<str>>(text: &str, roots: &[S]) -> usize {
    let words = folded_words(text);
    roots
        .iter()
        .filter(|root| words.iter().any(|w| w.starts_with(root.as_ref())))
        .count()
}

/// A meeting in passages (`passages`): its report, then its transcription
/// by blocks of `PASSAGE_SIZE` characters, each speaker named.
pub fn passages(project: &Project) -> Vec<Passage> {
    let date = project
        .meeting
        .as_ref()
        .map_or(project.created, |m| m.start);
    let passage = |ms: Option<i64>, text: String| Passage {
        project: project.id,
        title: project.title.clone(),
        date,
        ms,
        text,
    };
    let mut out = Vec::new();
    if let Some(report) = project
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        out.push(passage(None, report.to_string()));
    }
    let mut start: Option<i64> = None;
    let mut text = String::new();
    for segment in &project.segments {
        let from = *start.get_or_insert(segment.start);
        if !text.is_empty() {
            text.push(' ');
        }
        if let Some(speaker) = &segment.speaker {
            text += speaker;
            text += " : ";
        }
        text += &segment.text;
        if text.chars().count() >= PASSAGE_SIZE {
            out.push(passage(Some(from), std::mem::take(&mut text)));
            start = None;
        }
    }
    if let (Some(from), false) = (start, text.is_empty()) {
        out.push(passage(Some(from), text));
    }
    out
}

/// Selection by words (`retenir`): the passages that carry the most roots
/// of the question, the most recent meetings first when equal, as long as
/// they fit in `limit` characters.
pub fn select(question: &str, meetings: &[&Project], limit: usize) -> Vec<Passage> {
    let roots = roots(question);
    if roots.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, Passage)> = meetings
        .iter()
        .flat_map(|project| passages(project))
        .map(|p| (score(&p.text, &roots), p))
        .filter(|(score, _)| *score > 0)
        .collect();
    // Best score, then latest meeting, then the report before the passages
    // in the order of the recording.
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then(b.date.cmp(&a.date))
            .then(a.ms.unwrap_or(-1).cmp(&b.ms.unwrap_or(-1)))
    });
    let mut kept = Vec::new();
    let mut total = 0;
    for (_, passage) in scored {
        if kept.len() >= MAX_PASSAGES {
            break;
        }
        // 80: the header of the excerpt.
        let cost = passage.text.chars().count() + 80;
        if total + cost > limit {
            continue;
        }
        total += cost;
        kept.push(passage);
    }
    kept
}

/// "18 novembre 2026, à 4:12", or "18 novembre 2026, compte rendu"
/// (`repere`), in the given time zone.
pub fn marker<Tz: TimeZone>(passage: &Passage, zone: &Tz) -> String {
    let long = french_long_date(passage.date, zone);
    // `french_long_date` ends with " à 10:02": only the day is wanted here.
    let day = long.split(" à ").next().unwrap_or_default();
    match passage.ms {
        None => format!("{day}, compte rendu"),
        Some(ms) => {
            let s = ms.max(0) / 1000;
            if s >= 3600 {
                format!("{day}, à {}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
            } else {
                format!("{day}, à {}:{:02}", s / 60, s % 60)
            }
        }
    }
}

/// Instructions of the question to all the meetings.
pub fn meetings_instructions(language: &str, question: &str) -> String {
    format!(
        "Tu réponds à une question d'après des extraits numérotés de plusieurs réunions. Réponds en {}, brièvement, d'après les extraits seuls, et cite entre crochets le numéro de l'extrait qui porte chaque fait, comme [2]. Si les extraits ne disent pas la réponse, dis-le au lieu d'inventer.\n\nQuestion : {question}",
        language_name(language)
    )
}

/// A question asked to all the meetings (`reponseReunions`): the selected
/// passages, numbered, then a single call to the model. Returns the answer
/// and the passages read, in the order of their numbers: they are the ones
/// that name the meeting and the time, not the model. Projects that are not
/// meetings are left out. No passage: said without a call.
pub fn answer_meetings<E, Tz: TimeZone>(
    question: &str,
    projects: &[Project],
    limit: usize,
    zone: &Tz,
    mut ask: impl FnMut(&str, &str) -> Result<String, E>,
) -> Result<(String, Vec<Passage>), QuestionError<E>> {
    let question = question.trim();
    if question.is_empty() {
        return Err(QuestionError::EmptyQuestion);
    }
    let meetings: Vec<&Project> = projects.iter().filter(|p| p.meeting.is_some()).collect();
    let kept = select(question, &meetings, limit);
    let Some(first) = kept.first() else {
        return Ok((NO_PASSAGE.to_string(), Vec::new()));
    };
    let excerpts = kept
        .iter()
        .enumerate()
        .map(|(i, p)| format!("[{}] {}, {}\n{}", i + 1, p.title, marker(p, zone), p.text))
        .collect::<Vec<_>>()
        .join("\n\n");
    let language = projects
        .iter()
        .find(|p| p.id == first.project)
        .map_or("fr", |p| p.language.as_str());
    let answer = send(
        &excerpts,
        &meetings_instructions(language, question),
        &mut ask,
    )?;
    Ok((answer, kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::MeetingInfo;
    use chrono::FixedOffset;
    use std::convert::Infallible;

    const LIMIT: usize = 12_000;

    fn ok(answer: impl Into<String>) -> Result<String, Infallible> {
        Ok(answer.into())
    }

    fn long() -> Vec<Segment> {
        (0..3000)
            .map(|i| Segment::new(format!("mot{i}"), i * 100, i * 100 + 90))
            .collect()
    }

    fn date(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn meeting(title: &str, start: &str, summary: Option<&str>, segments: Vec<Segment>) -> Project {
        let start = date(start);
        Project {
            meeting: Some(MeetingInfo::new(start)),
            summary: summary.map(str::to_string),
            segments,
            ..Project::new(title, "fr", start)
        }
    }

    #[test]
    fn exact_prompts() {
        assert_eq!(
            answer_instructions("fr", "Qui paie ?"),
            "Tu réponds à une question sur la transcription d'un enregistrement audio. Réponds en français, brièvement, d'après le texte seul. Si le texte ne dit pas la réponse, dis-le au lieu d'inventer.\n\nQuestion : Qui paie ?"
        );
        assert_eq!(
            findings_instructions("en", "Qui paie ?"),
            "Tu réponds à une question sur la transcription d'un enregistrement audio. Réponds en anglais, brièvement, d'après le texte seul. Si le texte ne dit pas la réponse, dis-le au lieu d'inventer. Le texte réunit des relevés pris sur toute la durée de l'enregistrement.\n\nQuestion : Qui paie ?"
        );
        assert_eq!(
            chunk_instructions("Qui paie ?", "fr", 2, 5),
            "Tu lis la partie 2 sur 5 de la transcription d'un enregistrement audio. Relève en français, en trois phrases au plus, ce que cette partie dit pour répondre à la question. Si elle n'en dit rien, réponds par le seul mot RIEN.\n\nQuestion : Qui paie ?"
        );
        assert_eq!(
            meetings_instructions("fr", "Qui paie ?"),
            "Tu réponds à une question d'après des extraits numérotés de plusieurs réunions. Réponds en français, brièvement, d'après les extraits seuls, et cite entre crochets le numéro de l'extrait qui porte chaque fait, comme [2]. Si les extraits ne disent pas la réponse, dis-le au lieu d'inventer.\n\nQuestion : Qui paie ?"
        );
    }

    #[test]
    fn empty_finding_whatever_the_case() {
        for nothing in ["RIEN", "Rien.", " rien \n", "« RIEN »"] {
            assert!(is_nothing(nothing), "{nothing}");
        }
        assert!(!is_nothing("Rien de neuf sur le budget."));
        // Only blanks and punctuation are trimmed: a symbol is not.
        assert!(!is_nothing("+RIEN"));
        assert!(!is_nothing(""));
    }

    #[test]
    fn short_text_goes_at_once() {
        let segments = [Segment::new("Le budget est de 12 000 €.", 0, 900)];
        let mut calls = Vec::new();
        let answer = answer_in_steps(
            " Quel budget ? ",
            &segments,
            "fr",
            LIMIT,
            |i, t| {
                calls.push((i.to_string(), t.to_string()));
                ok("12 000 €.")
            },
            |_, _| panic!("no progress for a single call"),
        );
        assert_eq!(answer, Ok("12 000 €.".to_string()));
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, answer_instructions("fr", "Quel budget ?"));
        assert_eq!(calls[0].1, "Le budget est de 12 000 €.\n");
    }

    #[test]
    fn refuses_an_empty_question_or_an_empty_text() {
        let segments = [Segment::new("Bonjour.", 0, 900)];
        assert_eq!(
            answer_in_steps("  ", &segments, "fr", LIMIT, |_, _| ok("x"), |_, _| {}),
            Err(QuestionError::EmptyQuestion)
        );
        assert_eq!(
            answer_in_steps("Qui ?", &[], "fr", LIMIT, |_, _| ok("x"), |_, _| {}),
            Err(QuestionError::NothingToProcess)
        );
        assert_eq!(
            QuestionError::<Infallible>::EmptyQuestion.to_string(),
            "Posez une question."
        );
        assert_eq!(
            answer_in_steps(
                "Qui ?",
                &segments,
                "fr",
                LIMIT,
                |_, _| Err("coupé"),
                |_, _| {}
            ),
            Err(QuestionError::Ask("coupé"))
        );
    }

    #[test]
    fn long_text_is_read_over_its_whole_length() {
        let segments = long();
        let total = chunks(
            &export::text(&segments, Format::Txt, &ExportOptions::default()),
            8_000,
        )
        .len();
        assert!(total > 1);
        let mut calls: Vec<(String, String)> = Vec::new();
        let mut steps = Vec::new();
        let answer = answer_in_steps(
            "Que dit mot2999 ?",
            &segments,
            "fr",
            8_000,
            |i, t| {
                calls.push((i.to_string(), t.to_string()));
                // Only the last chunk carries the answer.
                if i.starts_with("Tu lis") {
                    ok(if t.contains("mot2999") {
                        " Il est dit à la fin. "
                    } else {
                        "Rien."
                    })
                } else {
                    ok("À la fin.")
                }
            },
            |rank, of| steps.push((rank, of)),
        );
        assert_eq!(answer, Ok("À la fin.".to_string()));
        assert_eq!(calls.len(), total + 1);
        assert_eq!(
            calls[0].0,
            chunk_instructions("Que dit mot2999 ?", "fr", 1, total)
        );
        assert!(calls[..total]
            .iter()
            .all(|(_, t)| t.chars().count() <= 8_000));
        let (last_instructions, findings) = &calls[total];
        assert_eq!(
            last_instructions,
            &findings_instructions("fr", "Que dit mot2999 ?")
        );
        assert_eq!(findings, "Il est dit à la fin.");
        assert_eq!(
            steps,
            (1..=total + 1)
                .map(|rank| (rank, total + 1))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn nothing_found_is_said_without_one_more_call() {
        let mut calls = 0;
        let answer = answer_in_steps(
            "Qui ?",
            &long(),
            "fr",
            8_000,
            |_, _| {
                calls += 1;
                ok("RIEN")
            },
            |_, _| {},
        );
        assert_eq!(answer, Ok(NO_ANSWER.to_string()));
        assert_eq!(
            calls,
            chunks(
                &export::text(&long(), Format::Txt, &ExportOptions::default()),
                8_000
            )
            .len()
        );
    }

    #[test]
    fn findings_too_long_are_cut_and_said() {
        let answer = answer_in_steps(
            "Qui ?",
            &long(),
            "fr",
            8_000,
            |i, _| {
                ok(if i.starts_with("Tu lis") {
                    "relevé ".repeat(1000)
                } else {
                    "Réponse.".to_string()
                })
            },
            |_, _| {},
        );
        assert_eq!(
            answer,
            Ok("Réponse.\n\n(Réponse partielle : les relevés dépassent ce que le modèle local lit d'un coup.)".to_string())
        );
    }

    #[test]
    fn roots_of_a_question() {
        assert_eq!(
            roots("Quelle décision pour les budgets ?"),
            ["decis", "budg"]
        );
        // Short words and stop words are left out, a root comes once.
        assert_eq!(roots("Que dit la réunion sur le prix, le Prix ?"), ["prix"]);
        assert!(roots("Et alors ?").is_empty());
        assert_eq!(roots("anticonstitutionnellement"), ["anticonstitution"]);
        assert_eq!(STOP_WORDS.len(), 72);
    }

    #[test]
    fn score_counts_roots_at_the_head_of_a_word() {
        let roots = roots("décision budgets");
        assert_eq!(score("On a DÉCISIONNÉ du budget.", &roots), 2);
        // As on the Mac, "décidé" does not carry the root "decis" of "décision".
        assert_eq!(score("On a décidé du budget.", &roots), 1);
        assert_eq!(score("Le sous-budget, indécis.", &roots), 1);
        assert_eq!(score("Rien à voir.", &roots), 0);
    }

    #[test]
    fn a_meeting_in_passages() {
        let mut segments = vec![Segment::new("a".repeat(400), 1_000, 2_000)];
        let mut second = Segment::new("b".repeat(400), 3_000, 4_000);
        second.speaker = Some("Loïc".to_string());
        segments.push(second);
        segments.push(Segment::new("la suite", 5_000, 6_000));
        let project = meeting(
            "Point budget",
            "2026-11-18T09:00:00Z",
            Some(" Le budget est voté. "),
            segments,
        );
        let found = passages(&project);
        assert_eq!(found.len(), 3);
        assert_eq!(
            (found[0].ms, found[0].text.as_str()),
            (None, "Le budget est voté.")
        );
        assert_eq!(found[1].ms, Some(1_000));
        assert_eq!(
            found[1].text,
            format!("{} Loïc : {}", "a".repeat(400), "b".repeat(400))
        );
        assert_eq!(
            (found[2].ms, found[2].text.as_str()),
            (Some(5_000), "la suite")
        );
        assert!(found
            .iter()
            .all(|p| p.project == project.id && p.date == date("2026-11-18T09:00:00Z")));
        // Without a report nor a segment: nothing.
        assert!(passages(&meeting("Vide", "2026-11-18T09:00:00Z", Some("  "), vec![])).is_empty());
    }

    #[test]
    fn selects_by_score_then_latest_then_order() {
        let old = meeting(
            "Ancienne",
            "2026-11-10T09:00:00Z",
            Some("Budget et décision."),
            vec![Segment::new("Le budget seul.", 0, 900)],
        );
        let recent = meeting(
            "Récente",
            "2026-11-18T09:00:00Z",
            Some("Le budget."),
            vec![
                Segment::new("Encore le budget.", 4_000, 4_900),
                Segment::new("Hors sujet.", 5_000, 5_900),
            ],
        );
        let kept = select("décision budget", &[&old, &recent], LIMIT);
        let seen: Vec<(&str, Option<i64>)> =
            kept.iter().map(|p| (p.title.as_str(), p.ms)).collect();
        assert_eq!(
            seen,
            [
                ("Ancienne", None),
                ("Récente", None),
                ("Récente", Some(4_000)),
                ("Ancienne", Some(0))
            ]
        );
        // What does not fit is skipped, the next one that fits is kept.
        let tight = select("décision budget", &[&old, &recent], 100);
        assert_eq!(tight.len(), 1);
        assert_eq!(tight[0].title, "Ancienne");
        assert!(select("et alors", &[&old], LIMIT).is_empty());
        assert!(select("licorne", &[&old], LIMIT).is_empty());
        // Twelve passages at most.
        let many: Vec<Project> = (0..20)
            .map(|i| {
                meeting(
                    &format!("R{i}"),
                    "2026-11-18T09:00:00Z",
                    Some("Le budget."),
                    vec![],
                )
            })
            .collect();
        assert_eq!(
            select("budget", &many.iter().collect::<Vec<_>>(), LIMIT).len(),
            MAX_PASSAGES
        );
    }

    #[test]
    fn marker_of_a_passage() {
        let paris = FixedOffset::east_opt(3600).unwrap();
        let mut passage = Passage {
            project: Uuid::new_v4(),
            title: "Point".to_string(),
            date: date("2026-11-18T23:30:00Z"),
            ms: Some(252_900),
            text: String::new(),
        };
        assert_eq!(marker(&passage, &paris), "19 novembre 2026, à 4:12");
        assert_eq!(marker(&passage, &Utc), "18 novembre 2026, à 4:12");
        passage.ms = Some(3_725_000);
        assert_eq!(marker(&passage, &Utc), "18 novembre 2026, à 1:02:05");
        passage.ms = None;
        assert_eq!(marker(&passage, &Utc), "18 novembre 2026, compte rendu");
    }

    #[test]
    fn question_to_all_the_meetings() {
        let mut english = meeting(
            "Budget review",
            "2026-11-18T09:00:00Z",
            Some("The budget is voted."),
            vec![Segment::new("We keep the budget.", 61_000, 62_000)],
        );
        english.language = "en".to_string();
        let file = Project {
            summary: Some("Budget d'un fichier.".to_string()),
            ..Project::new("Fichier", "fr", date("2026-11-19T09:00:00Z"))
        };
        let mut calls = Vec::new();
        let (answer, read) =
            answer_meetings(" Quel budget ? ", &[file, english], LIMIT, &Utc, |i, t| {
                calls.push((i.to_string(), t.to_string()));
                ok("Voté [1].")
            })
            .unwrap();
        assert_eq!(answer, "Voté [1].");
        assert_eq!(read.len(), 2, "a file that is not a meeting is left out");
        assert_eq!(calls.len(), 1);
        // The language is the one of the meeting of the first passage.
        assert_eq!(calls[0].0, meetings_instructions("en", "Quel budget ?"));
        assert_eq!(
            calls[0].1,
            "[1] Budget review, 18 novembre 2026, compte rendu\nThe budget is voted.\n\n[2] Budget review, 18 novembre 2026, à 1:01\nWe keep the budget."
        );
    }

    #[test]
    fn no_passage_is_said_without_a_call() {
        let project = meeting("Point", "2026-11-18T09:00:00Z", Some("Le budget."), vec![]);
        let asked = answer_meetings(
            "licorne",
            std::slice::from_ref(&project),
            LIMIT,
            &Utc,
            |_, _| -> Result<String, Infallible> { panic!("no call without a passage") },
        );
        assert_eq!(asked, Ok((NO_PASSAGE.to_string(), Vec::new())));
        assert_eq!(
            answer_meetings(" ", &[project], LIMIT, &Utc, |_, _| ok("x")),
            Err(QuestionError::EmptyQuestion)
        );
    }
}
