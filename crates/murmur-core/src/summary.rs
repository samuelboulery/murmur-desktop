//! The report of a meeting: templates, the exact prompts of the Mac app,
//! and the summary in steps for a text longer than what the model reads at
//! once. The model itself is a closure given by the caller.
//!
//! Lengths are counted in `char`s, where the Swift code counts grapheme
//! clusters: the two differ only on combined characters (emoji sequences,
//! decomposed accents), by a few units over a whole meeting.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::actions::{self, trim_title_edges, BULLET};
use crate::export::{self, ExportOptions, Format};
use crate::library::{normalize_tags, Segment};
use crate::text::{is_newline, is_space, lines, prefix, says_nothing, trim_spaces, words};

/// Characters the model of Apple Intelligence reads at once.
pub const LIMIT_APPLE: usize = 8_000;
/// Characters a model served by Ollama reads at once.
pub const LIMIT_OLLAMA: usize = 40_000;
/// Characters the embedded llama-server (8 192 tokens) reads at once.
pub const LIMIT_LOCAL: usize = 12_000;
/// Reduction passes at most: each divides the text by about ten.
pub const MAX_PASSES: usize = 3;
/// Title of the actions part, the one `actions::split` recognises.
pub const ACTIONS_TITLE: &str = "Actions";
/// Kept length of the user's own instructions, in characters.
pub const CUSTOM_LIMIT: usize = 1_000;
/// Notebook notes kept to guide the report, in characters.
pub const NOTES_LIMIT: usize = 1_500;
/// Vocabulary kept for the report, in characters.
pub const VOCABULARY_LIMIT: usize = 600;

/// Shape of the report asked from the model (`Gabarit`), with the raw
/// values kept in `MeetingInfo::template`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Template {
    #[default]
    #[serde(rename = "general")]
    General,
    #[serde(rename = "decisions")]
    Decisions,
    #[serde(rename = "equipe")]
    Team,
    #[serde(rename = "entretien")]
    Interview,
    #[serde(rename = "cours")]
    Course,
    #[serde(rename = "perso")]
    Custom,
}

impl Template {
    pub const ALL: [Template; 6] = [
        Template::General,
        Template::Decisions,
        Template::Team,
        Template::Interview,
        Template::Course,
        Template::Custom,
    ];

    /// Raw value, as kept in the files.
    pub fn as_str(self) -> &'static str {
        match self {
            Template::General => "general",
            Template::Decisions => "decisions",
            Template::Team => "equipe",
            Template::Interview => "entretien",
            Template::Course => "cours",
            Template::Custom => "perso",
        }
    }

    pub fn parse(raw: &str) -> Option<Template> {
        Self::ALL.into_iter().find(|t| t.as_str() == raw)
    }

    /// Displayed name.
    pub fn name(self) -> &'static str {
        match self {
            Template::General => "Résumé court",
            Template::Decisions => "Compte rendu et actions",
            Template::Team => "Point d'équipe",
            Template::Interview => "Entretien",
            Template::Course => "Cours",
            Template::Custom => "Instructions à moi",
        }
    }

    /// Parts of the report, in order; none for the short summary, which
    /// stays in bullets, nor for the user's own instructions.
    pub fn parts(self) -> &'static [&'static str] {
        match self {
            Template::General | Template::Custom => &[],
            Template::Decisions => &["En bref", "Sujets abordés", "Décisions", ACTIONS_TITLE],
            Template::Team => &["Avancées", "Blocages", "Prochaines étapes"],
            Template::Interview => &["Sujet", "Points clés", "Citations", "Suite"],
            Template::Course => &["Notions", "Exemples", "À retenir"],
        }
    }

    /// Shape instruction, added to the instructions of the summary. `None`:
    /// the short summary. `custom` is read only by `Template::Custom`; empty,
    /// it gives the short summary. `actions` false: without the "Actions"
    /// part, when they were collected apart (summary in chunks).
    pub fn shape(self, custom: &str, actions: bool) -> Option<String> {
        if self == Template::Custom {
            let c = prefix(custom.trim(), CUSTOM_LIMIT);
            return (!c.is_empty())
                .then(|| format!("sous la forme que l'utilisateur demande ici : {c}\n"));
        }
        let parts: Vec<&str> = self
            .parts()
            .iter()
            .copied()
            .filter(|p| actions || *p != ACTIONS_TITLE)
            .collect();
        if parts.is_empty() {
            return None;
        }
        let head = format!(
            "avec ces parties, dans cet ordre, chacune nommée sur sa propre ligne : {}. ",
            parts.join(", ")
        );
        if self != Template::Decisions {
            return Some(head + "Sous chaque partie, des puces courtes ; écris « Rien » sous une partie vide.");
        }
        Some(
            head + "En bref : deux ou trois phrases, sans puce, qui disent de quoi l'échange parlait et ce qui en ressort. "
                + "Sujets abordés : huit puces courtes au plus, une par sujet, les sujets proches regroupés, avec l'essentiel de ce qui "
                + "en a été dit. Décisions : une puce par chose tranchée. "
                + if actions {
                    "Actions : une puce par chose que quelqu'un va faire ou qu'on lui demande de faire, sous la forme « Qui : quoi (pour quand) ». "
                } else {
                    ""
                }
                + "Écris « Rien » sous une partie vide.",
        )
    }
}

/// French name of a language, in lowercase, as the prompts say it. The
/// region of a code is dropped ("fr-FR" gives "français"); an unknown code
/// is returned as it is.
pub fn language_name(code: &str) -> String {
    let lower = code.to_lowercase();
    let primary = lower.split(['-', '_']).next().unwrap_or_default();
    let name = match primary {
        "fr" => "français",
        "en" => "anglais",
        "es" => "espagnol",
        "de" => "allemand",
        "it" => "italien",
        "pt" => "portugais",
        "nl" => "néerlandais",
        "ja" => "japonais",
        "zh" => "chinois",
        "ko" => "coréen",
        "ru" => "russe",
        "pl" => "polonais",
        "sv" => "suédois",
        "da" => "danois",
        "nb" => "norvégien bokmål",
        "no" => "norvégien",
        "fi" => "finnois",
        "tr" => "turc",
        "uk" => "ukrainien",
        "el" => "grec",
        "cs" => "tchèque",
        "hu" => "hongrois",
        "ro" => "roumain",
        "ca" => "catalan",
        "ar" => "arabe",
        "hi" => "hindi",
        _ => return lower,
    };
    name.to_string()
}

/// Instructions of a summary sent at once.
pub fn instructions(language: &str, template: Template, custom: &str) -> String {
    let language = language_name(language);
    match template.shape(custom, true) {
        None => format!(
            "Tu résumes la transcription d'un enregistrement audio. Réponds en {language}, en trois à cinq puces courtes, sans introduction. N'invente rien qui ne soit pas dans le texte."
        ),
        Some(shape) => format!(
            "Tu fais le compte rendu de la transcription d'un enregistrement audio. Réponds en {language}, sans introduction, {shape} N'invente rien qui ne soit pas dans le texte."
        ),
    }
}

/// Instructions of one chunk. `actions`: the template has an "Actions"
/// part; the chunk then gives them apart, under a line "Actions :", for
/// `split_actions` to collect: the merge of a small model loses some.
pub fn chunk_instructions(language: &str, rank: usize, total: usize, actions: bool) -> String {
    let language = language_name(language);
    let apart = if actions {
        format!(
            "Puis une ligne « {ACTIONS_TITLE} : » suivie d'une puce par chose que quelqu'un dit qu'il va faire, propose de faire ou qu'on lui demande de faire, avec qui la fait, et pour quand si c'est dit ; « {ACTIONS_TITLE} : aucune » s'il n'y en a pas. "
        )
    } else {
        String::new()
    };
    format!(
        "Tu résumes un extrait (partie {rank} sur {total}) de la transcription d'un enregistrement audio. Réponds en {language}, en trois à cinq puces courtes, sans introduction. Garde les décisions, les chiffres et les noms. {apart}N'invente rien qui ne soit pas dans le texte."
    )
}

/// Instructions of the merge of the partial summaries. `actions` false: the
/// actions were collected chunk by chunk, the merge does not write their part.
pub fn merge_instructions(
    language: &str,
    template: Template,
    custom: &str,
    actions: bool,
) -> String {
    let language = language_name(language);
    match template.shape(custom, actions) {
        None => format!(
            "Voici, dans l'ordre, les résumés des parties successives d'un même enregistrement audio. Fais-en un seul résumé : réponds en {language}, en cinq à huit puces courtes, sans introduction et sans répéter une même idée. N'invente rien qui ne soit pas dans le texte."
        ),
        Some(shape) => format!(
            "Voici, dans l'ordre, les résumés des parties successives d'un même enregistrement audio. Fais-en un seul compte rendu : réponds en {language}, sans introduction et sans répéter une même idée, {shape} N'invente rien qui ne soit pas dans le texte."
        ),
    }
}

/// Instructions of the automatic title.
pub fn title_instructions(language: &str) -> String {
    format!(
        "Tu donnes un titre à la transcription d'un enregistrement audio. Réponds en {}, par un titre de huit mots au plus, sans ponctuation finale, sans guillemets et sans introduction. N'invente rien qui ne soit pas dans le texte.",
        language_name(language)
    )
}

/// Instructions of the automatic tags. Those already in use are given to
/// the model, for it to take them up instead of inventing close ones.
pub fn tag_instructions<S: AsRef<str>>(language: &str, in_use: &[S]) -> String {
    let mut instructions = format!(
        "Tu classes le compte rendu d'un enregistrement par sujet. Réponds en {}, par une à trois étiquettes de un à trois mots chacune (un sujet, un projet, un client), sur une seule ligne, séparées par des virgules, sans introduction ni ponctuation finale. N'invente rien qui ne soit pas dans le texte.",
        language_name(language)
    );
    if !in_use.is_empty() {
        let known: Vec<&str> = in_use.iter().take(40).map(AsRef::as_ref).collect();
        instructions +=
            " Étiquettes déjà en usage, à reprendre telles quelles dès qu'elles conviennent : ";
        instructions += &known.join(", ");
        instructions += ".";
    }
    instructions
}

/// Added to the instructions of the final answer: the notes taken during
/// the recording say what matters to the user. Empty without a note.
pub fn notes_guide(notes: Option<&str>) -> String {
    match notes.map(str::trim).filter(|n| !n.is_empty()) {
        None => String::new(),
        Some(n) => format!(
            " Pendant l'enregistrement, l'utilisateur a pris ces notes, chacune à sa position :\n{}\nElles disent ce qui compte pour lui : appuie-toi dessus pour choisir ce que tu gardes, sans rien y ajouter.",
            prefix(n, NOTES_LIMIT)
        ),
    }
}

/// Added to the instructions of the final answer: the user's vocabulary,
/// for the model that writes to restore a proper noun the transcription
/// got wrong. Empty without a term.
pub fn vocabulary_guide<S: AsRef<str>>(terms: &[S]) -> String {
    let mut list = String::new();
    let mut length = 0;
    for term in terms
        .iter()
        .map(|t| t.as_ref().trim())
        .filter(|t| !t.is_empty())
    {
        let added = term.chars().count() + if list.is_empty() { 0 } else { 2 };
        if length + added > VOCABULARY_LIMIT {
            break;
        }
        if !list.is_empty() {
            list += ", ";
        }
        list += term;
        length += added;
    }
    if list.is_empty() {
        return String::new();
    }
    format!(
        " Noms propres et termes du domaine de l'utilisateur : {list}. Quand la transcription en donne une forme approchante, écris-les exactement ainsi. N'en ajoute aucun qui n'y figure pas."
    )
}

/// Text sent to the model: the segments joined on one line, cut at `limit`
/// on the end of a word. Also says whether it was cut.
pub fn text(segments: &[Segment], limit: usize) -> (String, bool) {
    let full = export::text(segments, Format::Txt, &ExportOptions::default());
    let head = prefix(&full, limit);
    if head.len() == full.len() {
        return (full, false);
    }
    let end = head
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(head.len(), |(i, _)| i);
    (head[..end].to_string(), true)
}

/// Chunks of `limit` characters at most, cut on a blank: the whole text
/// goes through, in order, without overlap. A word longer than `limit` is
/// cut clean, so that the cutting always ends.
pub fn chunks(text: &str, limit: usize) -> Vec<String> {
    let limit = limit.max(1);
    let mut rest = text.trim();
    let mut out = Vec::new();
    loop {
        let head = prefix(rest, limit);
        if head.len() == rest.len() {
            break;
        }
        let cut = head
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .filter(|&i| i > 0)
            .unwrap_or(head.len());
        out.push(rest[..cut].to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

/// Segments as the model must read them: each turn of a named or numbered
/// speaker starts with the name ("Loïc : ..."), its segments in a row
/// joined. Without it, the model cannot tell who takes on an action.
/// Segments without a speaker ("Moi : ...") stay as they are.
pub fn by_turns(segments: &[Segment]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut previous: Option<&str> = None;
    for segment in segments {
        match (&segment.speaker, out.last_mut()) {
            (Some(name), Some(last)) if previous == Some(name.as_str()) => {
                last.text = format!("{} {}", last.text, segment.text);
                last.end = segment.end;
            }
            (Some(name), _) => out.push(segment.with_text(format!("{name} : {}", segment.text))),
            (None, _) => out.push(segment.clone()),
        }
        previous = segment.speaker.as_deref();
    }
    out
}

/// The answer of a chunk cut at its line "Actions :": the notes before,
/// the actions after (on the same line or in bullets), without "aucune".
/// Without that line: everything in the notes.
pub fn split_actions(partial: &str) -> (String, Vec<String>) {
    let all = lines(partial);
    let bare = |line: &str| -> String {
        let line = trim_spaces(line);
        let line = BULLET
            .find(line)
            .map_or(line, |bullet| &line[bullet.end()..]);
        trim_title_edges(line).to_string()
    };
    let Some(title) = all.iter().position(|line| {
        let t = bare(line).to_lowercase();
        t == "actions"
            || ["actions:", "actions :", "actions\u{00A0}:"]
                .iter()
                .any(|start| t.starts_with(start))
    }) else {
        return (partial.to_string(), Vec::new());
    };
    let mut after: Vec<&str> = Vec::new();
    if let Some((_, same_line)) = all[title].split_once(':') {
        after.push(same_line);
    }
    after.extend(&all[title + 1..]);
    let found = after
        .into_iter()
        .map(bare)
        .filter(|action| {
            let w = words(action);
            !w.is_empty() && !says_nothing(&w)
        })
        .collect();
    (all[..title].join("\n").trim().to_string(), found)
}

/// What `summarize_in_steps` needs besides the text and the model.
#[derive(Debug, Clone, Copy)]
pub struct SummaryOptions<'a> {
    /// Language of the answer, as a code ("fr").
    pub language: &'a str,
    pub template: Template,
    /// The user's own instructions, read by `Template::Custom` only.
    pub custom: &'a str,
    /// Notebook notes, to guide the final answer.
    pub notes: Option<&'a str>,
    /// Proper nouns and terms of the user's field.
    pub vocabulary: &'a [String],
    /// Characters the model reads at once (`LIMIT_LOCAL`, `LIMIT_OLLAMA`...).
    pub limit: usize,
}

impl<'a> SummaryOptions<'a> {
    /// A short summary in `language`, without notes or vocabulary.
    pub fn new(language: &'a str, limit: usize) -> Self {
        Self {
            language,
            template: Template::General,
            custom: "",
            notes: None,
            vocabulary: &[],
            limit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SummaryError<E> {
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
) -> Result<String, SummaryError<E>> {
    if text.is_empty() {
        return Err(SummaryError::NothingToProcess);
    }
    ask(instructions, text).map_err(SummaryError::Ask)
}

/// Summarises with the model behind `ask(instructions, text)`. A text that
/// fits in `options.limit` goes at once; otherwise each chunk is summarised,
/// then the partial summaries are merged: the whole length is covered.
/// `progress` gets the rank of the current call and the number of calls of
/// the pass. Pass `by_turns(segments)` for the model to know who speaks.
///
/// To cancel, return an error from `ask`: it comes back as
/// `SummaryError::Ask`.
pub fn summarize_in_steps<E>(
    segments: &[Segment],
    options: &SummaryOptions<'_>,
    mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    mut progress: impl FnMut(usize, usize),
) -> Result<String, SummaryError<E>> {
    let SummaryOptions {
        language,
        template,
        custom,
        ..
    } = *options;
    // The guides leave with the instructions of the final answer: their
    // room is taken from the text, like that of the user's own instructions.
    let guide = notes_guide(options.notes) + &vocabulary_guide(options.vocabulary);
    let shape_length = match template {
        Template::Custom => template
            .shape(custom, true)
            .map_or(0, |s| s.chars().count()),
        _ => 0,
    };
    let room = options
        .limit
        .saturating_sub(guide.chars().count() + shape_length);
    // With no room left, nothing fits but an empty text.
    let fits = |text: &str| text.chars().count() <= room;
    let mut notes = export::text(segments, Format::Txt, &ExportOptions::default());
    if fits(&notes) {
        return send(
            &notes,
            &(instructions(language, template, custom) + &guide),
            &mut ask,
        );
    }
    // Template with an "Actions" part: collected in each chunk of the text,
    // then put back as they are under the report. Over an hour of meeting,
    // the merge of the local model lost one in four.
    let apart = template.parts().contains(&ACTIONS_TITLE);
    let mut collected: Vec<String> = Vec::new();
    let mut passes = 0;
    while !fits(&notes) && passes < MAX_PASSES {
        passes += 1;
        let collecting = apart && passes == 1;
        let pieces = chunks(&notes, room);
        let mut partials = Vec::with_capacity(pieces.len());
        for (i, piece) in pieces.iter().enumerate() {
            progress(i + 1, pieces.len() + 1);
            let partial = send(
                piece,
                &chunk_instructions(language, i + 1, pieces.len(), collecting),
                &mut ask,
            )?;
            if !collecting {
                partials.push(partial);
                continue;
            }
            let (without, found) = split_actions(&partial);
            partials.push(without);
            for action in found {
                let lower = action.to_lowercase();
                if !collected.iter().any(|c| c.to_lowercase() == lower) {
                    collected.push(action);
                }
            }
        }
        progress(pieces.len() + 1, pieces.len() + 1);
        notes = partials.join("\n");
    }
    // The model did not shorten enough in `MAX_PASSES` passes: the merge
    // reads what fits, and the summary says so.
    let cut = !fits(&notes);
    if cut {
        notes = chunks(&notes, room).into_iter().next().unwrap_or_default();
    }
    let mut answer = send(
        &notes,
        &(merge_instructions(language, template, custom, !apart) + &guide),
        &mut ask,
    )?;
    if apart {
        // An "Actions" part the merge wrote anyway is dropped: the collected
        // list is the one that counts.
        let split = actions::split(&answer);
        let list = if collected.is_empty() {
            "Rien".to_string()
        } else {
            collected
                .iter()
                .map(|a| format!("• {a}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        answer = [split.before, split.after]
            .into_iter()
            .filter(|part| !part.is_empty())
            .chain([format!("{ACTIONS_TITLE}\n{list}")])
            .collect::<Vec<_>>()
            .join("\n\n");
    }
    if cut {
        answer += "\n\n(Résumé partiel : le modèle local n'a pas assez condensé le texte.)";
    }
    Ok(answer)
}

/// Short title of the transcription, from its raw segments cut at `limit`.
/// May come back empty when the model answers nothing usable.
pub fn title<E>(
    segments: &[Segment],
    language: &str,
    limit: usize,
    mut ask: impl FnMut(&str, &str) -> Result<String, E>,
) -> Result<String, SummaryError<E>> {
    let (sent, _) = text(segments, limit);
    send(&sent, &title_instructions(language), &mut ask).map(|answer| clean_title(&answer))
}

/// Tags proposed for a transcription, from its report (short, so a single
/// call).
pub fn tags<E, S: AsRef<str>>(
    summary: &str,
    language: &str,
    in_use: &[S],
    limit: usize,
    mut ask: impl FnMut(&str, &str) -> Result<String, E>,
) -> Result<Vec<String>, SummaryError<E>> {
    let (sent, _) = text(&[Segment::new(summary, 0, 0)], limit);
    send(&sent, &tag_instructions(language, in_use), &mut ask).map(|answer| clean_tags(&answer))
}

/// First line, without quotation marks or final dot, cut at 80 characters
/// on the end of a word.
pub fn clean_title(answer: &str) -> String {
    let first = answer
        .split(is_newline)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let title = trim_spaces(first).trim_matches(|c| "\"«»''\u{201C}\u{201D} .".contains(c));
    let title = trim_spaces(title);
    let head = prefix(title, 80);
    if head.len() == title.len() {
        return title.to_string();
    }
    let end = head
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(head.len(), |(i, _)| i);
    // Cut inside a list ("budget, Claire, client,"): no dangling comma.
    head[..end]
        .trim_end_matches(|c: char| ",;:".contains(c) || c.is_whitespace())
        .to_string()
}

static NUMBERING: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\s*\d+[.)]\s+").expect("literal pattern is valid"));

/// The answer of the model cut at commas, semicolons and lines; without
/// bullet, number, quotation marks, hash or announcement ("Étiquettes :").
/// A sentence is not a tag: nothing past 40 characters, three tags at most.
pub fn clean_tags(answer: &str) -> Vec<String> {
    let edges = |c: char| "\"«»''\u{201C}\u{201D}#•*-\u{2013}\u{2014}.".contains(c) || is_space(c);
    let raw = answer.split([',', ';', '\n']).map(|piece| {
        let last = piece.rsplit(':').next().unwrap_or_default();
        NUMBERING.replace(last, "").trim_matches(edges).to_string()
    });
    let mut tags = normalize_tags(raw.filter(|tag| tag.chars().count() <= 40));
    tags.truncate(3);
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::extract;
    use std::convert::Infallible;

    const SHORT_FR: &str = "Tu résumes la transcription d'un enregistrement audio. Réponds en français, en trois à cinq puces courtes, sans introduction. N'invente rien qui ne soit pas dans le texte.";

    #[test]
    fn a_title_cut_inside_a_list_keeps_no_comma() {
        let answer = "Calendrier livraisons, date ajustée, budget, Claire, licences, tableau, client, dossier des réunions";
        let title = clean_title(answer);
        assert!(title.chars().count() <= 80);
        assert!(!title.ends_with(','), "{title}");
        assert!(title.ends_with("client"), "{title}");
    }

    fn long() -> Vec<Segment> {
        (0..3000)
            .map(|i| Segment::new(format!("mot{i}"), i * 100, i * 100 + 90))
            .collect()
    }

    fn long_meeting() -> Vec<Segment> {
        (0..120)
            .map(|i| Segment::new("mot ".repeat(50), i * 1000, i * 1000 + 900))
            .collect()
    }

    fn options(limit: usize) -> SummaryOptions<'static> {
        SummaryOptions::new("fr", limit)
    }

    fn ok(answer: impl Into<String>) -> Result<String, Infallible> {
        Ok(answer.into())
    }

    #[test]
    fn exact_prompts() {
        assert_eq!(instructions("fr", Template::General, ""), SHORT_FR);
        assert_eq!(
            instructions("en", Template::Decisions, "ignored"),
            "Tu fais le compte rendu de la transcription d'un enregistrement audio. Réponds en anglais, sans introduction, avec ces parties, dans cet ordre, chacune nommée sur sa propre ligne : En bref, Sujets abordés, Décisions, Actions. En bref : deux ou trois phrases, sans puce, qui disent de quoi l'échange parlait et ce qui en ressort. Sujets abordés : huit puces courtes au plus, une par sujet, les sujets proches regroupés, avec l'essentiel de ce qui en a été dit. Décisions : une puce par chose tranchée. Actions : une puce par chose que quelqu'un va faire ou qu'on lui demande de faire, sous la forme « Qui : quoi (pour quand) ». Écris « Rien » sous une partie vide. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            merge_instructions("fr", Template::Team, "", true),
            "Voici, dans l'ordre, les résumés des parties successives d'un même enregistrement audio. Fais-en un seul compte rendu : réponds en français, sans introduction et sans répéter une même idée, avec ces parties, dans cet ordre, chacune nommée sur sa propre ligne : Avancées, Blocages, Prochaines étapes. Sous chaque partie, des puces courtes ; écris « Rien » sous une partie vide. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            merge_instructions("fr", Template::General, "", true),
            "Voici, dans l'ordre, les résumés des parties successives d'un même enregistrement audio. Fais-en un seul résumé : réponds en français, en cinq à huit puces courtes, sans introduction et sans répéter une même idée. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            chunk_instructions("fr", 2, 5, false),
            "Tu résumes un extrait (partie 2 sur 5) de la transcription d'un enregistrement audio. Réponds en français, en trois à cinq puces courtes, sans introduction. Garde les décisions, les chiffres et les noms. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            chunk_instructions("fr", 1, 2, true),
            "Tu résumes un extrait (partie 1 sur 2) de la transcription d'un enregistrement audio. Réponds en français, en trois à cinq puces courtes, sans introduction. Garde les décisions, les chiffres et les noms. Puis une ligne « Actions : » suivie d'une puce par chose que quelqu'un dit qu'il va faire, propose de faire ou qu'on lui demande de faire, avec qui la fait, et pour quand si c'est dit ; « Actions : aucune » s'il n'y en a pas. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            title_instructions("fr"),
            "Tu donnes un titre à la transcription d'un enregistrement audio. Réponds en français, par un titre de huit mots au plus, sans ponctuation finale, sans guillemets et sans introduction. N'invente rien qui ne soit pas dans le texte."
        );
        assert_eq!(
            tag_instructions("fr", &["Budget", "Client X"]),
            "Tu classes le compte rendu d'un enregistrement par sujet. Réponds en français, par une à trois étiquettes de un à trois mots chacune (un sujet, un projet, un client), sur une seule ligne, séparées par des virgules, sans introduction ni ponctuation finale. N'invente rien qui ne soit pas dans le texte. Étiquettes déjà en usage, à reprendre telles quelles dès qu'elles conviennent : Budget, Client X."
        );
        assert!(!tag_instructions::<&str>("fr", &[]).contains("déjà en usage"));
        assert_eq!(
            notes_guide(Some(" 0:12  Budget à revoir\n")),
            " Pendant l'enregistrement, l'utilisateur a pris ces notes, chacune à sa position :\n0:12  Budget à revoir\nElles disent ce qui compte pour lui : appuie-toi dessus pour choisir ce que tu gardes, sans rien y ajouter."
        );
        assert_eq!(
            vocabulary_guide(&["Zéphyr Atlas", " QRTX "]),
            " Noms propres et termes du domaine de l'utilisateur : Zéphyr Atlas, QRTX. Quand la transcription en donne une forme approchante, écris-les exactement ainsi. N'en ajoute aucun qui n'y figure pas."
        );
    }

    #[test]
    fn templates() {
        assert_eq!(Template::ALL.len(), 6);
        assert_eq!(
            Template::parse("perso").map(Template::name),
            Some("Instructions à moi")
        );
        assert!(Template::Custom.parts().is_empty());
        assert_eq!(Template::parse("inconnu"), None);
        for template in Template::ALL {
            assert_eq!(
                serde_json::to_string(&template).unwrap(),
                format!("\"{}\"", template.as_str())
            );
            assert_eq!(Template::parse(template.as_str()), Some(template));
        }
        assert_eq!(
            Template::Decisions.as_str(),
            crate::library::MeetingInfo::new(chrono::DateTime::UNIX_EPOCH).template
        );
        assert!(instructions("fr", Template::Decisions, "")
            .contains("En bref, Sujets abordés, Décisions, Actions"));
        assert!(merge_instructions("fr", Template::Team, "", true)
            .contains("Avancées, Blocages, Prochaines étapes"));
        assert!(instructions("fr", Template::Course, "").contains("Notions, Exemples, À retenir"));
        assert!(instructions("fr", Template::Interview, "")
            .contains("Sujet, Points clés, Citations, Suite"));
    }

    #[test]
    fn custom_template() {
        let custom = instructions(
            "fr",
            Template::Custom,
            "  Trois parties : Contexte, Risques, Suite.\n",
        );
        assert!(custom.contains("demande ici : Trois parties : Contexte, Risques, Suite.\n"));
        assert!(
            custom.contains("français")
                && custom.contains("N'invente rien")
                && !custom.contains("puces")
        );
        assert!(
            merge_instructions("fr", Template::Custom, "Trois parties", true)
                .contains("demande ici : Trois parties\n")
        );
        // Empty: the short summary.
        assert_eq!(instructions("fr", Template::Custom, ""), SHORT_FR);
        assert_eq!(instructions("fr", Template::Custom, " \n "), SHORT_FR);
        assert_eq!(
            merge_instructions("fr", Template::Custom, "", true),
            merge_instructions("fr", Template::General, "", true)
        );
        assert!(
            instructions("fr", Template::Custom, &"a".repeat(5_000))
                .chars()
                .count()
                < CUSTOM_LIMIT + 300
        );
        // No effect on the other templates.
        assert_eq!(
            instructions("fr", Template::Decisions, "Trois parties"),
            instructions("fr", Template::Decisions, "")
        );
    }

    #[test]
    fn language_names() {
        for (code, name) in [
            ("fr", "français"),
            ("en", "anglais"),
            ("es", "espagnol"),
            ("de", "allemand"),
            ("it", "italien"),
            ("pt", "portugais"),
            ("nl", "néerlandais"),
        ] {
            assert_eq!(language_name(code), name);
        }
        assert_eq!(language_name("fr-FR"), "français");
        assert_eq!(language_name("en_US"), "anglais");
        assert_eq!(language_name("auto"), "auto");
    }

    #[test]
    fn guides_are_bounded() {
        assert!(notes_guide(None).is_empty() && notes_guide(Some("  \n")).is_empty());
        assert!(notes_guide(Some("0:12  Budget à revoir")).contains("0:12  Budget à revoir"));
        assert!(notes_guide(Some(&"a".repeat(5_000))).chars().count() < NOTES_LIMIT + 400);
        assert!(vocabulary_guide::<&str>(&[]).is_empty() && vocabulary_guide(&[" "]).is_empty());
        let many: Vec<String> = (0..400).map(|i| format!("terme{i}")).collect();
        let guide = vocabulary_guide(&many);
        assert!(guide.chars().count() < VOCABULARY_LIMIT + 250);
        assert!(guide.contains("terme0, terme1,") && !guide.contains("terme399"));
    }

    #[test]
    fn long_text_is_cut_on_a_word() {
        let (sent, cut) = text(&long(), LIMIT_APPLE);
        assert!(cut && sent.chars().count() <= LIMIT_APPLE);
        let last = sent.split(' ').next_back().unwrap();
        assert!(last.starts_with("mot") && last[3..].parse::<u32>().is_ok());
        assert!(long().iter().any(|s| s.text == last));
        let (sent, cut) = text(&long()[..10], LIMIT_APPLE);
        assert!(!cut && sent.ends_with("mot9\n"));
    }

    #[test]
    fn chunks_cover_the_whole_text() {
        let full = export::text(&long(), Format::Txt, &ExportOptions::default());
        let pieces = chunks(&full, LIMIT_APPLE);
        assert!(pieces.len() > 1 && pieces.iter().all(|p| p.chars().count() <= LIMIT_APPLE));
        assert_eq!(pieces.join(" ").split_whitespace().count(), 3000);
        assert_eq!(pieces.join(" "), full.trim());
        let lengths: Vec<usize> = chunks(&"a".repeat(25), 10)
            .iter()
            .map(String::len)
            .collect();
        assert_eq!(lengths, [10, 10, 5]);
        // The cut is the last blank inside the head, even when the head ends on
        // a whole word: same as the Swift code.
        assert_eq!(chunks("été été été", 7), ["été", "été été"]);
        assert_eq!(chunks("  ", 5), Vec::<String>::new());
        assert_eq!(chunks("abc", 0), ["a", "b", "c"]);
    }

    #[test]
    fn long_summary_goes_chunk_by_chunk_then_merges() {
        let pieces = chunks(
            &export::text(&long(), Format::Txt, &ExportOptions::default()),
            LIMIT_APPLE,
        );
        let mut calls: Vec<(String, String)> = Vec::new();
        let mut steps: Vec<String> = Vec::new();
        let answer = summarize_in_steps(
            &long(),
            &options(LIMIT_APPLE),
            |instructions, text| {
                calls.push((instructions.to_string(), text.to_string()));
                ok(format!("• {}", text.chars().count()))
            },
            |i, n| steps.push(format!("{i}/{n}")),
        )
        .unwrap();
        assert_eq!(calls.len(), pieces.len() + 1);
        let sent: Vec<&str> = calls[..pieces.len()].iter().map(|c| c.1.as_str()).collect();
        assert_eq!(sent, pieces);
        assert!(calls[0].0.contains("français"));
        assert!(calls.last().unwrap().0.contains("parties successives"));
        assert!(!answer.contains("Résumé partiel"));
        assert_eq!(steps.last().unwrap(), &format!("{0}/{0}", pieces.len() + 1));
        assert_eq!(steps[0], format!("1/{}", pieces.len() + 1));
    }

    #[test]
    fn short_stubborn_and_empty() {
        let mut calls = 0;
        let mut seen = String::new();
        summarize_in_steps(
            &long()[..10],
            &options(LIMIT_APPLE),
            |i, _| {
                calls += 1;
                seen = i.to_string();
                ok("•")
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(seen, SHORT_FR);

        // A model that does not condense: stop after three passes, said in the summary.
        let mut calls = 0;
        let stubborn = summarize_in_steps(
            &long(),
            &options(LIMIT_APPLE),
            |_, text| {
                calls += 1;
                ok(text)
            },
            |_, _| {},
        )
        .unwrap();
        assert!(stubborn
            .ends_with("\n\n(Résumé partiel : le modèle local n'a pas assez condensé le texte.)"));
        assert!(calls > 3 * 3);

        let empty = summarize_in_steps(&[], &options(LIMIT_APPLE), |_, _| ok(""), |_, _| {});
        assert_eq!(empty, Err(SummaryError::NothingToProcess));
        assert!(empty.unwrap_err().to_string().contains("Rien à traiter"));

        let failed = summarize_in_steps(
            &long(),
            &options(LIMIT_APPLE),
            |_, _| Err::<String, _>("modèle arrêté"),
            |_, _| {},
        );
        assert_eq!(failed, Err(SummaryError::Ask("modèle arrêté")));
        assert_eq!(failed.unwrap_err().to_string(), "modèle arrêté");
    }

    #[test]
    fn template_and_guides_reach_the_model() {
        let mut seen = String::new();
        let one = [Segment::new("Bonjour", 0, 900)];
        let course = SummaryOptions {
            template: Template::Course,
            ..options(LIMIT_APPLE)
        };
        summarize_in_steps(
            &one,
            &course,
            |i, _| {
                seen = i.to_string();
                ok("x")
            },
            |_, _| {},
        )
        .unwrap();
        assert!(seen.contains("Notions, Exemples, À retenir"));

        let vocabulary = ["Zéphyr Atlas".to_string()];
        let with_terms = SummaryOptions {
            vocabulary: &vocabulary,
            ..options(LIMIT_APPLE)
        };
        summarize_in_steps(
            &[Segment::new("On parle de zéfir atlas", 0, 900)],
            &with_terms,
            |i, _| {
                seen = i.to_string();
                ok("x")
            },
            |_, _| {},
        )
        .unwrap();
        assert!(seen.contains("Zéphyr Atlas"));

        // In chunks: the notes guide the final answer only.
        let mut passes: Vec<String> = Vec::new();
        let with_notes = SummaryOptions {
            template: Template::Decisions,
            notes: Some("0:12  Budget à revoir"),
            ..options(LIMIT_APPLE)
        };
        summarize_in_steps(
            &long_meeting(),
            &with_notes,
            |i, _| {
                passes.push(i.to_string());
                ok("• court")
            },
            |_, _| {},
        )
        .unwrap();
        assert!(passes.len() > 2);
        assert!(passes[..passes.len() - 1]
            .iter()
            .all(|p| !p.contains("Budget")));
        assert!(passes.last().unwrap().contains("0:12  Budget à revoir"));

        // The user's own instructions take their room from the text.
        let custom = "a".repeat(900);
        let tight = SummaryOptions {
            template: Template::Custom,
            custom: &custom,
            ..options(1_000)
        };
        let mut texts: Vec<usize> = Vec::new();
        summarize_in_steps(
            &long()[..100],
            &tight,
            |_, t| {
                texts.push(t.chars().count());
                ok("•")
            },
            |_, _| {},
        )
        .unwrap();
        assert!(texts.len() > 2 && texts.iter().all(|&n| n <= 1_000 - 900));
    }

    #[test]
    fn actions_are_collected_chunk_by_chunk() {
        let mut chunk = 0;
        let mut merge = String::new();
        let decisions = SummaryOptions {
            template: Template::Decisions,
            ..options(LIMIT_APPLE)
        };
        let answer = summarize_in_steps(
            &long_meeting(),
            &decisions,
            |instructions, _| {
                if !instructions.contains("(partie ") {
                    merge = instructions.to_string();
                    return ok("En bref\nUn point.\n\nActions\n• Inventée");
                }
                chunk += 1;
                ok(match chunk {
                    1 => "• Budget revu\nActions :\n* Léa envoie le devis\n- Hugo relance l'école (vendredi)",
                    2 => "• Dates\n**Actions :** Léa envoie le devis",
                    _ => "• Suite\nActions : aucune",
                })
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(
            extract(&answer),
            ["Léa envoie le devis", "Hugo relance l'école (vendredi)"]
        );
        assert_eq!(answer, "En bref\nUn point.\n\nActions\n• Léa envoie le devis\n• Hugo relance l'école (vendredi)");
        assert!(
            merge.contains("En bref, Sujets abordés, Décisions.") && !merge.contains("Qui : quoi")
        );
        assert!(chunk >= 3);

        // No action collected: the part says so.
        let none = summarize_in_steps(
            &long_meeting(),
            &decisions,
            |i, _| {
                ok(if i.contains("(partie ") {
                    "• Point\nActions : aucune"
                } else {
                    "En bref\nUn point."
                })
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(none, "En bref\nUn point.\n\nActions\nRien");
    }

    #[test]
    fn turns_start_with_who_speaks() {
        let named = |text: &str, start: i64, end: i64, who: &str| Segment {
            speaker: Some(who.into()),
            ..Segment::new(text, start, end)
        };
        let turns = by_turns(&[
            named("Bonjour.", 0, 900, "Loïc"),
            named("Ça va ?", 900, 1500, "Loïc"),
            Segment::new("Moi : Oui.", 1500, 2000),
            Segment::new("Moi : Et toi ?", 2000, 2500),
            named("Très bien.", 2500, 3000, "Loïc"),
            named("Salut.", 3000, 3400, "Léa"),
        ]);
        let texts: Vec<&str> = turns.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Loïc : Bonjour. Ça va ?",
                "Moi : Oui.",
                "Moi : Et toi ?",
                "Loïc : Très bien.",
                "Léa : Salut."
            ]
        );
        assert_eq!((turns[0].start, turns[0].end), (0, 1500));
        assert_eq!(turns[0].speaker.as_deref(), Some("Loïc"));
        assert!(by_turns(&[]).is_empty());
    }

    #[test]
    fn actions_of_a_chunk() {
        let (notes, found) =
            split_actions("• Un point\n• Actions à venir\nActions : * Noé envoie le mot de passe");
        assert_eq!(notes, "• Un point\n• Actions à venir");
        assert_eq!(found, ["Noé envoie le mot de passe"]);
        assert_eq!(
            split_actions("• Un point"),
            ("• Un point".to_string(), vec![])
        );
        assert!(!chunk_instructions("fr", 1, 2, false).contains("Actions"));
        let (notes, found) = split_actions(
            "• Budget revu\n- Actions\u{00A0}: \n1. Léa écrit\n• Rien d'autre\n\n• Hugo relit",
        );
        assert_eq!(notes, "• Budget revu");
        assert_eq!(found, ["Léa écrit", "Hugo relit"]);
    }

    #[test]
    fn titles_and_tags_are_cleaned() {
        assert_eq!(
            clean_title("« Le point de l'équipe. »\nautre ligne"),
            "Le point de l'équipe"
        );
        assert_eq!(clean_title("\n  \"Budget 2027\"  "), "Budget 2027");
        assert_eq!(clean_title("   "), "");
        let long_title = clean_title(&"mot ".repeat(40));
        assert!(long_title.chars().count() <= 80 && long_title.ends_with("mot"));

        assert_eq!(
            clean_tags("Étiquettes : « budget », #Client X.\n- RH\n- Trop"),
            ["budget", "Client X", "RH"]
        );
        assert_eq!(
            clean_tags(
                "1. Budget\n2) Une phrase bien trop longue pour passer pour une étiquette\nVoici :"
            ),
            ["Budget"]
        );
        assert_eq!(
            clean_tags("Budget; BUDGET, \u{2013} été"),
            ["Budget", "été"]
        );

        let mut seen = (String::new(), String::new());
        let found = title(
            &[Segment::new("Bonjour à tous", 0, 900)],
            "fr",
            LIMIT_APPLE,
            |i, t| {
                seen = (i.into(), t.into());
                ok("« Point d'équipe. »")
            },
        )
        .unwrap();
        assert_eq!(found, "Point d'équipe");
        assert!(seen.0.contains("huit mots") && seen.1 == "Bonjour à tous\n");
        let found = tags(
            "• Budget validé",
            "fr",
            &["Budget"],
            LIMIT_APPLE,
            |i, t| {
                seen = (i.into(), t.into());
                ok("Budget, Client X")
            },
        )
        .unwrap();
        assert_eq!(found, ["Budget", "Client X"]);
        assert!(seen.0.contains("déjà en usage") && seen.1 == "• Budget validé\n");
        assert_eq!(
            title(&[], "fr", LIMIT_APPLE, |_, _| ok("x")),
            Err(SummaryError::NothingToProcess)
        );
    }
}
