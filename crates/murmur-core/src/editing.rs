//! The transcription editor, ported from `Edition` and `EtatFichier` of
//! VueFichiers.swift: every edit is an `EditOp` applied to a project, and
//! `History` gives the edits back one by one. Also the finishing touches
//! after the merge: favorites from the marks of a meeting, and the automatic
//! cleaning of the text.
//!
//! Not ported: edits of the translation and of live subtitles, the playback
//! helpers (`realigner`, `plageMot`, `vitesse`), telling voices apart
//! (`distinguerVoix`, an external tool) and the vocabulary suggestion read
//! from a typed correction (`Correction.reperer`).

use std::collections::VecDeque;
use std::ops::Range;

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::actions;
use crate::library::{Project, Segment};
use crate::text::{fold, is_newline, lines, trim_spaces};

/// Punctuation and blanks on either side of a text.
static EDGES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[\p{P}\p{Zs}\t]+|[\p{P}\p{Zs}\t]+$").expect("literal pattern is valid")
});

/// Marks of a meeting, in ms: the segment being spoken at each mark becomes
/// a favorite. Before the first segment, the first one gets it. `segments`
/// are in time order.
pub fn mark(segments: &[Segment], marks: &[i64]) -> Vec<Segment> {
    let mut out = segments.to_vec();
    if out.is_empty() {
        return out;
    }
    for &mark in marks {
        let current = out.iter().rposition(|s| s.start <= mark).unwrap_or(0);
        out[current].favorite = true;
    }
    out
}

/// Cleaning: drops segments that are only an annotation ("*musique*",
/// "[rires]"), merges segments repeated in a row, and reduces a word
/// repeated three times or more in a row to one. Twice is left alone:
/// "nous nous", "très très" are French. The favorite and the speaker of the
/// first segment of each group are kept.
pub fn clean(segments: &[Segment]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for segment in segments {
        let text = collapse_repetitions(segment.text.trim());
        if text.is_empty() || is_annotation(&text) {
            continue;
        }
        match out.last_mut() {
            Some(last) if cleaning_key(&last.text) == cleaning_key(&text) => {
                last.end = last.end.max(segment.end);
                last.favorite = last.favorite || segment.favorite;
            }
            _ => out.push(segment.with_text(text)),
        }
    }
    out
}

/// A segment that is nothing but an annotation between asterisks or square
/// brackets. Parentheses are left: they are also used in a dictated sentence.
pub fn is_annotation(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next_back()) {
        (Some(first), Some(last)) => (first == '*' && last == '*') || (first == '[' && last == ']'),
        _ => false,
    }
}

/// A word repeated three times or more in a row counts once ("le le le
/// chat" gives "le chat"). Twice in a row stays.
pub fn collapse_repetitions(text: &str) -> String {
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let key = cleaning_key(words[i]);
        let mut j = i + 1;
        while j < words.len() && !key.is_empty() && cleaning_key(words[j]) == key {
            j += 1;
        }
        out.push(words[i]);
        if j - i == 2 {
            out.push(words[i + 1]);
        }
        i = j;
    }
    out.join(" ")
}

/// Comparison of the cleaning: no case, no accents, no punctuation or blank
/// on the edges.
fn cleaning_key(text: &str) -> String {
    EDGES.replace_all(&fold(text), "").into_owned()
}

// MARK: Edits

/// Which end of a segment `EditOp::Adjust` moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    Start,
    End,
}

/// One edit of the transcription editor, as the interface sends it:
/// `{"type": "set_text", "index": 3, "text": "..."}`. Every index is a rank
/// in `Project::segments`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditOp {
    /// Corrects the text of a segment (`modifierTexte`). A text that brings
    /// a line break splits the segment there, as Enter does on the Mac.
    SetText { index: usize, text: String },
    /// Merges a segment with the next one. The Mac only merges into
    /// sentences (`MergeSentences`); this follows the same rules for two.
    Merge { index: usize },
    /// Splits a segment before the character `at` of its text (`scinder`).
    Split { index: usize, at: usize },
    /// Gives a segment its speaker (`assigner`); none or blank removes it.
    SetSpeaker {
        index: usize,
        speaker: Option<String>,
    },
    /// Renames a speaker everywhere (`renommerPersonne`).
    RenameSpeaker { old: String, new: String },
    /// Removes a segment (`supprimer`).
    Delete { index: usize },
    /// Removes every segment with the same text as this one, without case,
    /// accents or blanks on the edges (`supprimerOccurrences`).
    DeleteOccurrences { index: usize },
    /// Adds an empty segment right after this one, at its end (`inserer`).
    InsertAfter { index: usize },
    /// Makes a segment a favorite, or not any more (`basculerFavori`).
    ToggleFavorite { index: usize },
    /// Moves one end of a segment by `ms` (`ajuster`).
    Adjust { index: usize, edge: Edge, ms: i64 },
    /// Shifts every time by `ms`, never below zero (`decaler`).
    Shift { ms: i64 },
    /// Groups the segments up to each end of sentence (`fusionnerEnPhrases`).
    MergeSentences,
    /// Cleans the text (`nettoyer`, see `clean`).
    Clean,
    /// Replaces everywhere, without case or accents (`remplacer`).
    ReplaceAll { find: String, replace: String },
    /// Replaces one occurrence, counted from 0 inside its segment
    /// (`remplacer(_:par:a:)`, see `positions`).
    ReplaceOne {
        find: String,
        replace: String,
        segment: usize,
        occurrence: usize,
    },
    /// Checks or unchecks an action of the meeting (`cocher`).
    ToggleAction { index: usize },
    /// Renames the project (`Bibliotheque.renommer`). `Library::save` keeps
    /// the title already on disk: persist a rename with `Library::rename`.
    RenameProject { title: String },
}

/// An edit that cannot be applied; the project is left as it was.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("Segment {index} introuvable : la transcription en compte {len}.")]
    SegmentOutOfRange { index: usize, len: usize },
    #[error("Position {at} hors du segment {index} : son texte compte {len} caractères.")]
    PositionOutOfRange { index: usize, at: usize, len: usize },
    #[error("Le segment {index} est le dernier : aucun segment à fusionner après lui.")]
    NoNextSegment { index: usize },
    #[error("Action {index} introuvable : la réunion en compte {len}.")]
    ActionOutOfRange { index: usize, len: usize },
    #[error("Occurrence {occurrence} de « {find} » introuvable dans le segment {segment}.")]
    OccurrenceNotFound {
        find: String,
        segment: usize,
        occurrence: usize,
    },
}

/// Applies one edit and returns the edited project; `project` is not
/// touched. An index or a position out of bounds is an error (the Mac
/// ignores it silently). A blank name or title changes nothing, as on the
/// Mac. `modified` is the caller's to set.
pub fn apply(project: &Project, op: &EditOp) -> Result<Project, EditError> {
    let mut out = project.clone();
    let segments = &mut out.segments;
    let len = segments.len();
    let checked = |index: usize| {
        if index < len {
            Ok(index)
        } else {
            Err(EditError::SegmentOutOfRange { index, len })
        }
    };
    match op {
        EditOp::SetText { index, text } => {
            let i = checked(*index)?;
            if text.contains(is_newline) {
                split_at_breaks(segments, i, text);
            } else {
                segments[i].text = text.clone();
            }
        }
        EditOp::Merge { index } => {
            let i = checked(*index)?;
            if i + 1 >= len {
                return Err(EditError::NoNextSegment { index: i });
            }
            let next = segments.remove(i + 1);
            let first = &mut segments[i];
            first.text = join_texts(&first.text, &next.text);
            // Two tracks of a meeting overlap: the next segment may end first.
            first.end = first.end.max(next.end);
            first.favorite |= next.favorite;
        }
        EditOp::Split { index, at } => {
            let i = checked(*index)?;
            let text = &segments[i].text;
            let chars = text.chars().count();
            if *at > chars {
                return Err(EditError::PositionOutOfRange {
                    index: i,
                    at: *at,
                    len: chars,
                });
            }
            let cut = text.char_indices().nth(*at).map_or(text.len(), |(b, _)| b);
            let broken = format!("{}\n{}", &text[..cut], &text[cut..]);
            split_at_breaks(segments, i, &broken);
        }
        EditOp::SetSpeaker { index, speaker } => {
            let i = checked(*index)?;
            segments[i].speaker = speaker
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string);
        }
        EditOp::RenameSpeaker { old, new } => {
            actions::rename_speaker(&mut out, old, new);
        }
        EditOp::Delete { index } => {
            segments.remove(checked(*index)?);
        }
        EditOp::DeleteOccurrences { index } => {
            let key = |text: &str| fold(text.trim());
            let target = key(&segments[checked(*index)?].text);
            segments.retain(|s| key(&s.text) != target);
        }
        EditOp::InsertAfter { index } => {
            let i = checked(*index)?;
            let end = segments[i].end;
            segments.insert(i + 1, Segment::new("", end, end));
        }
        EditOp::ToggleFavorite { index } => {
            let i = checked(*index)?;
            segments[i].favorite = !segments[i].favorite;
        }
        EditOp::Adjust { index, edge, ms } => {
            let s = &mut segments[checked(*index)?];
            match edge {
                // The start stays between 0 and the end, the end never
                // comes before the start.
                Edge::Start => s.start = s.start.saturating_add(*ms).max(0).min(s.end),
                Edge::End => s.end = s.end.saturating_add(*ms).max(s.start),
            }
        }
        EditOp::Shift { ms } => {
            for s in segments.iter_mut() {
                s.start = s.start.saturating_add(*ms).max(0);
                s.end = s.end.saturating_add(*ms).max(0);
            }
        }
        EditOp::MergeSentences => *segments = merge_sentences(segments),
        EditOp::Clean => *segments = clean(segments),
        EditOp::ReplaceAll { find, replace } => {
            for s in segments.iter_mut() {
                let found = matches(&s.text, find);
                if !found.is_empty() {
                    s.text = replace_ranges(&s.text, &found, replace);
                }
            }
        }
        EditOp::ReplaceOne {
            find,
            replace,
            segment,
            occurrence,
        } => {
            let s = &mut segments[checked(*segment)?];
            let found = matches(&s.text, find);
            let Some(range) = found.get(*occurrence) else {
                return Err(EditError::OccurrenceNotFound {
                    find: find.clone(),
                    segment: *segment,
                    occurrence: *occurrence,
                });
            };
            s.text = replace_ranges(&s.text, std::slice::from_ref(range), replace);
        }
        EditOp::ToggleAction { index } => {
            let actions = out.meeting.as_mut().map(|m| &mut m.actions);
            let len = actions.as_ref().map_or(0, |a| a.len());
            match actions.and_then(|a| a.get_mut(*index)) {
                Some(action) => action.done = !action.done,
                None => return Err(EditError::ActionOutOfRange { index: *index, len }),
            }
        }
        EditOp::RenameProject { title } => {
            let title = title.trim();
            if !title.is_empty() {
                out.title = title.to_string();
            }
        }
    }
    Ok(out)
}

/// Two texts as one, a single space between them.
fn join_texts(first: &str, second: &str) -> String {
    [first.trim(), second.trim()]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits the segment `index` at each line break of `text` (`scinder`). The
/// time is shared in proportion to the characters, an empty part counting
/// for one: the start of the first part and the end of the last do not
/// move. Favorite and speaker follow every part.
// "\r\n" is one break here, as text pasted on Windows has it; the Mac's
// `components(separatedBy: .newlines)` would leave an empty segment between.
fn split_at_breaks(segments: &mut Vec<Segment>, index: usize, text: &str) {
    let whole = segments[index].clone();
    let parts: Vec<&str> = lines(text).into_iter().map(trim_spaces).collect();
    let weights: Vec<i64> = parts
        .iter()
        .map(|p| i64::try_from(p.chars().count()).unwrap_or(i64::MAX).max(1))
        .collect();
    let total: i64 = weights.iter().sum();
    let (mut from, mut done) = (whole.start, 0);
    let pieces: Vec<Segment> = parts
        .iter()
        .zip(&weights)
        .map(|(part, weight)| {
            done += weight;
            let to = if done == total {
                whole.end
            } else {
                whole.start + (whole.end - whole.start) * done / total
            };
            let piece = Segment {
                start: from,
                end: to,
                ..whole.with_text(*part)
            };
            from = to;
            piece
        })
        .collect();
    segments.splice(index..=index, pieces);
}

/// Groups consecutive segments up to an end of sentence (. ! ? …): start of
/// the first, end of the last, favorite if one of them is, speaker of the
/// first. Empty segments are dropped.
fn merge_sentences(segments: &[Segment]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut current: Option<Segment> = None;
    for segment in segments {
        let text = segment.text.trim();
        let Some(last) = text.chars().last() else {
            continue;
        };
        let merged = match current.take() {
            Some(c) => Segment {
                text: format!("{} {text}", c.text),
                end: segment.end,
                favorite: c.favorite || segment.favorite,
                ..c
            },
            None => segment.with_text(text),
        };
        if ".!?…".contains(last) {
            out.push(merged);
        } else {
            current = Some(merged);
        }
    }
    out.extend(current);
    out
}

// MARK: Search and replace

/// One occurrence of a searched text: the rank of its segment, then its rank
/// inside this segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub segment: usize,
    pub occurrence: usize,
}

/// Number of occurrences of `find` in `text`, without case or accents:
/// "murmur" finds "Murmûr". An empty search finds nothing.
pub fn occurrences(find: &str, text: &str) -> usize {
    matches(text, find).len()
}

/// Every occurrence of `find`, in reading order.
pub fn positions(find: &str, segments: &[Segment]) -> Vec<Position> {
    segments
        .iter()
        .enumerate()
        .flat_map(|(segment, s)| {
            (0..occurrences(find, &s.text)).map(move |occurrence| Position {
                segment,
                occurrence,
            })
        })
        .collect()
}

/// Rank, among the `total` occurrences left, of the one to aim at after a
/// replacement at `rank`: what `replace` itself holds of the search is
/// skipped (replacing "murmur" by "murmur.app" must not loop in place).
pub fn next_after(rank: usize, find: &str, replace: &str, total: usize) -> usize {
    if total == 0 {
        0
    } else {
        (rank + occurrences(find, replace)) % total
    }
}

/// Byte ranges of `find` in `text`, without case or accents, from left to
/// right and without overlap.
fn matches(text: &str, find: &str) -> Vec<Range<usize>> {
    let needle = fold(find);
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    // The folded text and, for each of its bytes, where the character it
    // comes from starts in `text`: folding changes lengths ("ß" gives "ss",
    // a combining accent gives nothing).
    let mut folded = String::with_capacity(text.len());
    let mut starts: Vec<usize> = Vec::with_capacity(text.len());
    let mut buffer = [0; 4];
    for (start, c) in text.char_indices() {
        folded.push_str(&fold(c.encode_utf8(&mut buffer)));
        starts.resize(folded.len(), start);
    }
    let mut from = 0;
    while let Some(found) = folded[from..].find(&needle) {
        let begin = from + found;
        let mut end = begin + needle.len();
        // A match that stops inside a letter folded to several takes it whole.
        while end < starts.len() && starts[end] == starts[end - 1] {
            end += 1;
        }
        // Up to the next character that folds to something: a combining
        // accent after the last letter goes with it.
        out.push(starts[begin]..starts.get(end).copied().unwrap_or(text.len()));
        from = end;
    }
    out
}

/// `text` with each of `ranges` (in order, without overlap) replaced.
fn replace_ranges(text: &str, ranges: &[Range<usize>], replace: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for range in ranges {
        out.push_str(&text[copied..range.start]);
        out.push_str(replace);
        copied = range.end;
    }
    out.push_str(&text[copied..]);
    out
}

// MARK: Undo

/// The undo stack of the editor (`EtatFichier.annulations`): the segments as
/// they were before each edit, the most recent last, `History::MAX` levels
/// at most. As on the Mac, a level holds the segments and nothing else of
/// the project, so undoing an edit never takes back a report written or a
/// title given since; and there is no redo.
#[derive(Debug, Clone, Default)]
pub struct History {
    levels: VecDeque<Vec<Segment>>,
    /// Segment being typed in: its successive `SetText` make one level.
    typing: Option<usize>,
}

impl History {
    /// `EtatFichier.annulationsMax`.
    pub const MAX: usize = 100;

    pub fn new() -> Self {
        Self::default()
    }

    /// Number of edits that can be undone.
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Forgets everything: another project is opened, or transcribed again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Keeps the segments of `before`, the project as it is before an edit.
    /// Past `MAX` levels the oldest is dropped.
    pub fn push(&mut self, before: &Project) {
        if self.levels.len() == Self::MAX {
            self.levels.pop_front();
        }
        self.levels.push_back(before.segments.clone());
    }

    /// Undoes the last edit: `current` with the segments it had before.
    /// `None` when there is nothing to undo.
    pub fn undo(&mut self, current: &Project) -> Option<Project> {
        let segments = self.levels.pop_back()?;
        self.typing = None;
        Some(Project {
            segments,
            ..current.clone()
        })
    }

    /// The field being typed in loses the cursor: the next keystroke in the
    /// same segment starts a new level.
    pub fn end_typing(&mut self) {
        self.typing = None;
    }

    /// Applies `op` and keeps what it takes to undo it (`modifierAffiches`).
    /// An edit that leaves the segments as they were adds no level, and
    /// successive keystrokes in one segment add a single one.
    pub fn apply(&mut self, project: &Project, op: &EditOp) -> Result<Project, EditError> {
        let after = apply(project, op)?;
        let typed = match op {
            EditOp::SetText { index, text } if !text.contains(is_newline) => Some(*index),
            _ => None,
        };
        if after.segments != project.segments {
            if typed.is_none() || typed != self.typing {
                self.push(project);
            }
            self.typing = typed;
        } else if typed.is_none() {
            self.typing = None;
        }
        Ok(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Action, MeetingInfo};
    use chrono::{TimeZone, Utc};

    fn project(texts: &[&str]) -> Project {
        let now = Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let mut p = Project::new("Point hebdo", "fr-FR", now);
        p.segments = texts
            .iter()
            .enumerate()
            .map(|(i, t)| Segment::new(*t, i as i64 * 1000, i as i64 * 1000 + 900))
            .collect();
        p
    }

    fn texts(p: &Project) -> Vec<&str> {
        p.segments.iter().map(|s| s.text.as_str()).collect()
    }

    fn out_of_range(p: &Project, op: EditOp, index: usize) {
        let len = p.segments.len();
        assert_eq!(
            apply(p, &op),
            Err(EditError::SegmentOutOfRange { index, len }),
            "{op:?}"
        );
    }

    #[test]
    fn ops_read_from_json() {
        let op: EditOp =
            serde_json::from_str(r#"{"type":"set_text","index":1,"text":"Bonjour"}"#).unwrap();
        assert_eq!(
            op,
            EditOp::SetText {
                index: 1,
                text: "Bonjour".into()
            }
        );
        let op: EditOp = serde_json::from_str(r#"{"type":"set_speaker","index":0}"#).unwrap();
        assert_eq!(
            op,
            EditOp::SetSpeaker {
                index: 0,
                speaker: None
            }
        );
        assert_eq!(
            serde_json::to_string(&EditOp::Adjust {
                index: 2,
                edge: Edge::End,
                ms: -100
            })
            .unwrap(),
            r#"{"type":"adjust","index":2,"edge":"end","ms":-100}"#
        );
        assert_eq!(
            serde_json::to_string(&EditOp::MergeSentences).unwrap(),
            r#"{"type":"merge_sentences"}"#
        );
        assert!(serde_json::from_str::<EditOp>(r#"{"type":"translate"}"#).is_err());
    }

    #[test]
    fn set_text_corrects_and_keeps_the_rest() {
        let mut p = project(&["Bonjour a tous", "Merci"]);
        p.segments[0].favorite = true;
        p.segments[0].speaker = Some("Claire".into());
        let edited = apply(
            &p,
            &EditOp::SetText {
                index: 0,
                text: "Bonjour à tous".into(),
            },
        )
        .unwrap();
        assert_eq!(texts(&edited), ["Bonjour à tous", "Merci"]);
        assert!(edited.segments[0].favorite);
        assert_eq!(edited.segments[0].speaker.as_deref(), Some("Claire"));
        assert_eq!(texts(&p), ["Bonjour a tous", "Merci"], "the input is kept");
        out_of_range(
            &p,
            EditOp::SetText {
                index: 2,
                text: "x".into(),
            },
            2,
        );
    }

    #[test]
    fn set_text_with_a_line_break_splits() {
        let mut p = project(&["Un deux trois"]);
        p.segments[0] = Segment {
            favorite: true,
            speaker: Some("Karim".into()),
            ..Segment::new("Un deux trois", 1000, 2000)
        };
        let edited = apply(
            &p,
            &EditOp::SetText {
                index: 0,
                text: "Un deux \r\n trois\n".into(),
            },
        )
        .unwrap();
        assert_eq!(texts(&edited), ["Un deux", "trois", ""]);
        // Weights 7, 5 and 1 (an empty part counts for one) over 1000 ms.
        let times: Vec<(i64, i64)> = edited.segments.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(times, [(1000, 1538), (1538, 1923), (1923, 2000)]);
        assert!(edited
            .segments
            .iter()
            .all(|s| s.favorite && s.speaker.as_deref() == Some("Karim")));
    }

    #[test]
    fn split_shares_the_time_by_characters() {
        let p = project(&["Bonjour à tous", "Merci"]);
        let edited = apply(&p, &EditOp::Split { index: 0, at: 9 }).unwrap();
        assert_eq!(texts(&edited), ["Bonjour à", "tous", "Merci"]);
        // 9 characters then 4, over 900 ms: 900 * 9 / 13 = 623.
        assert_eq!((edited.segments[0].start, edited.segments[0].end), (0, 623));
        assert_eq!(
            (edited.segments[1].start, edited.segments[1].end),
            (623, 900)
        );
        // Both ends are positions: an empty part comes out.
        assert_eq!(
            texts(&apply(&p, &EditOp::Split { index: 1, at: 0 }).unwrap()),
            ["Bonjour à tous", "", "Merci"]
        );
        assert_eq!(
            texts(&apply(&p, &EditOp::Split { index: 1, at: 5 }).unwrap()),
            ["Bonjour à tous", "Merci", ""]
        );
        assert_eq!(
            apply(&p, &EditOp::Split { index: 1, at: 6 }),
            Err(EditError::PositionOutOfRange {
                index: 1,
                at: 6,
                len: 5
            })
        );
        out_of_range(&p, EditOp::Split { index: 2, at: 0 }, 2);
    }

    #[test]
    fn merge_joins_a_segment_with_the_next() {
        let mut p = project(&[" Bonjour ", "à tous.", "Merci"]);
        p.segments[0].speaker = Some("Claire".into());
        p.segments[1].favorite = true;
        p.segments[1].speaker = Some("Karim".into());
        let edited = apply(&p, &EditOp::Merge { index: 0 }).unwrap();
        assert_eq!(texts(&edited), ["Bonjour à tous.", "Merci"]);
        let merged = &edited.segments[0];
        assert_eq!((merged.start, merged.end), (0, 1900));
        assert!(merged.favorite);
        assert_eq!(merged.speaker.as_deref(), Some("Claire"));
        assert_eq!(
            apply(&p, &EditOp::Merge { index: 2 }),
            Err(EditError::NoNextSegment { index: 2 })
        );
        out_of_range(&p, EditOp::Merge { index: 3 }, 3);
        // An empty segment adds no blank.
        let p = project(&["", "Merci"]);
        assert_eq!(
            texts(&apply(&p, &EditOp::Merge { index: 0 }).unwrap()),
            ["Merci"]
        );
    }

    #[test]
    fn set_speaker_assigns_and_removes() {
        let p = project(&["Bonjour", "Merci"]);
        let speaker = |name: Option<&str>| EditOp::SetSpeaker {
            index: 1,
            speaker: name.map(str::to_string),
        };
        let named = apply(&p, &speaker(Some("  Claire \n"))).unwrap();
        assert_eq!(named.segments[1].speaker.as_deref(), Some("Claire"));
        assert_eq!(named.segments[0].speaker, None);
        assert_eq!(
            apply(&named, &speaker(None)).unwrap().segments[1].speaker,
            None
        );
        assert_eq!(
            apply(&named, &speaker(Some("  "))).unwrap().segments[1].speaker,
            None
        );
        out_of_range(
            &p,
            EditOp::SetSpeaker {
                index: 2,
                speaker: None,
            },
            2,
        );
    }

    #[test]
    fn rename_speaker_everywhere() {
        let mut p = project(&["Bonjour", "Merci", "Au revoir"]);
        for (i, name) in ["Intervenant 1", "Intervenant 12", "Intervenant 1"]
            .iter()
            .enumerate()
        {
            p.segments[i].speaker = Some(name.to_string());
        }
        p.summary = Some("Intervenant 1 ouvre, Intervenant 12 conclut.".into());
        let mut meeting = MeetingInfo::new(p.created);
        meeting.actions = vec![Action::new("Intervenant 1 : envoyer le plan")];
        p.meeting = Some(meeting);
        let rename = |new: &str| EditOp::RenameSpeaker {
            old: "Intervenant 1".into(),
            new: new.into(),
        };
        let edited = apply(&p, &rename(" Claire ")).unwrap();
        let speakers: Vec<_> = edited
            .segments
            .iter()
            .map(|s| s.speaker.as_deref())
            .collect();
        assert_eq!(
            speakers,
            [Some("Claire"), Some("Intervenant 12"), Some("Claire")]
        );
        assert_eq!(
            edited.summary.as_deref(),
            Some("Claire ouvre, Intervenant 12 conclut.")
        );
        assert_eq!(
            edited.meeting.unwrap().actions[0].text,
            "Claire : envoyer le plan"
        );
        // A blank or identical name changes nothing.
        assert_eq!(apply(&p, &rename("  ")).unwrap(), p);
        assert_eq!(apply(&p, &rename("Intervenant 1")).unwrap(), p);
    }

    #[test]
    fn delete_removes_one_segment() {
        let p = project(&["Un", "Deux", "Trois"]);
        assert_eq!(
            texts(&apply(&p, &EditOp::Delete { index: 1 }).unwrap()),
            ["Un", "Trois"]
        );
        out_of_range(&p, EditOp::Delete { index: 3 }, 3);
        out_of_range(&project(&[]), EditOp::Delete { index: 0 }, 0);
    }

    #[test]
    fn delete_occurrences_removes_the_same_text() {
        let p = project(&["Sous-titrage", "Bonjour", " sous-titrage ", "SOUS-TITRAGE"]);
        assert_eq!(
            texts(&apply(&p, &EditOp::DeleteOccurrences { index: 2 }).unwrap()),
            ["Bonjour"]
        );
        out_of_range(&p, EditOp::DeleteOccurrences { index: 4 }, 4);
    }

    #[test]
    fn insert_after_adds_an_empty_segment() {
        let mut p = project(&["Un", "Deux"]);
        p.segments[0].favorite = true;
        let edited = apply(&p, &EditOp::InsertAfter { index: 0 }).unwrap();
        assert_eq!(texts(&edited), ["Un", "", "Deux"]);
        assert_eq!(edited.segments[1], Segment::new("", 900, 900));
        out_of_range(&p, EditOp::InsertAfter { index: 2 }, 2);
    }

    #[test]
    fn toggle_favorite_both_ways() {
        let p = project(&["Un", "Deux"]);
        let on = apply(&p, &EditOp::ToggleFavorite { index: 1 }).unwrap();
        assert_eq!(on.favorites(), 1);
        assert!(on.segments[1].favorite);
        let off = apply(&on, &EditOp::ToggleFavorite { index: 1 }).unwrap();
        assert_eq!(off, p);
        out_of_range(&p, EditOp::ToggleFavorite { index: 2 }, 2);
    }

    #[test]
    fn adjust_keeps_start_before_end() {
        let p = project(&["Un", "Deux"]);
        let adjust = |edge, ms| EditOp::Adjust { index: 1, edge, ms };
        let times = |op: &EditOp| {
            let s = &apply(&p, op).unwrap().segments[1];
            (s.start, s.end)
        };
        assert_eq!(times(&adjust(Edge::Start, 100)), (1100, 1900));
        assert_eq!(times(&adjust(Edge::Start, 5000)), (1900, 1900));
        assert_eq!(times(&adjust(Edge::Start, -5000)), (0, 1900));
        assert_eq!(times(&adjust(Edge::End, -100)), (1000, 1800));
        assert_eq!(times(&adjust(Edge::End, -5000)), (1000, 1000));
        assert_eq!(times(&adjust(Edge::End, i64::MAX)), (1000, i64::MAX));
        out_of_range(
            &p,
            EditOp::Adjust {
                index: 2,
                edge: Edge::End,
                ms: 100,
            },
            2,
        );
    }

    #[test]
    fn shift_moves_every_time() {
        let p = project(&["Un", "Deux"]);
        let times = |ms| -> Vec<(i64, i64)> {
            apply(&p, &EditOp::Shift { ms })
                .unwrap()
                .segments
                .iter()
                .map(|s| (s.start, s.end))
                .collect()
        };
        assert_eq!(times(100), [(100, 1000), (1100, 2000)]);
        assert_eq!(times(-950), [(0, 0), (50, 950)]);
        assert_eq!(
            apply(&project(&[]), &EditOp::Shift { ms: 100 })
                .unwrap()
                .segments,
            []
        );
    }

    #[test]
    fn merge_sentences_groups_up_to_a_full_stop() {
        let mut p = project(&["Bonjour à", " tous. ", "  ", "Qui commence ?", "Moi"]);
        p.segments[0].speaker = Some("Claire".into());
        p.segments[1].favorite = true;
        let edited = apply(&p, &EditOp::MergeSentences).unwrap();
        assert_eq!(texts(&edited), ["Bonjour à tous.", "Qui commence ?", "Moi"]);
        let first = &edited.segments[0];
        assert_eq!((first.start, first.end), (0, 1900));
        assert!(first.favorite);
        assert_eq!(first.speaker.as_deref(), Some("Claire"));
        assert_eq!(
            (edited.segments[2].start, edited.segments[2].end),
            (4000, 4900)
        );
    }

    #[test]
    fn clean_is_an_edit() {
        let p = project(&["[rires]", "Oui oui oui d'accord.", "oui d'accord"]);
        assert_eq!(
            texts(&apply(&p, &EditOp::Clean).unwrap()),
            ["Oui d'accord."]
        );
    }

    #[test]
    fn replace_all_without_case_or_accents() {
        let mut p = project(&["Murmûr écoute, MURMUR écrit.", "Rien ici", "murmur"]);
        p.segments[0].speaker = Some("Claire".into());
        p.segments[2].favorite = true;
        let edited = apply(
            &p,
            &EditOp::ReplaceAll {
                find: "murmur".into(),
                replace: "L'app".into(),
            },
        )
        .unwrap();
        assert_eq!(
            texts(&edited),
            ["L'app écoute, L'app écrit.", "Rien ici", "L'app"]
        );
        // Speaker and favorite follow the segment.
        assert_eq!(edited.segments[0].speaker.as_deref(), Some("Claire"));
        assert!(edited.segments[2].favorite);
        // An empty search, or one that is not there, changes nothing.
        for find in ["", "absent"] {
            let op = EditOp::ReplaceAll {
                find: find.into(),
                replace: "x".into(),
            };
            assert_eq!(apply(&p, &op).unwrap(), p);
        }
    }

    #[test]
    fn replace_one_occurrence() {
        let p = project(&["Zoé et zoe", "ZOÉ"]);
        let one = |segment, occurrence| EditOp::ReplaceOne {
            find: "zoe".into(),
            replace: "Léa".into(),
            segment,
            occurrence,
        };
        assert_eq!(
            texts(&apply(&p, &one(0, 1)).unwrap()),
            ["Zoé et Léa", "ZOÉ"]
        );
        assert_eq!(
            texts(&apply(&p, &one(1, 0)).unwrap()),
            ["Zoé et zoe", "Léa"]
        );
        assert_eq!(
            apply(&p, &one(0, 2)),
            Err(EditError::OccurrenceNotFound {
                find: "zoe".into(),
                segment: 0,
                occurrence: 2
            })
        );
        out_of_range(&p, one(2, 0), 2);
    }

    #[test]
    fn search_counts_and_aims() {
        assert_eq!(occurrences("murmur", "Murmûr, murmur et MURMUR"), 3);
        assert_eq!(occurrences("", "texte"), 0);
        assert_eq!(occurrences("aa", "aaaa"), 2, "no overlap");
        let p = project(&["Zoé et zoe", "rien", "ZOÉ"]);
        let at = |segment, occurrence| Position {
            segment,
            occurrence,
        };
        assert_eq!(
            positions("zoe", &p.segments),
            [at(0, 0), at(0, 1), at(2, 0)]
        );
        // "murmur" replaced by "murmur.app": the next one, not the same again.
        assert_eq!(next_after(0, "murmur", "murmur.app", 3), 1);
        assert_eq!(next_after(2, "murmur", "mot", 2), 0);
        assert_eq!(next_after(0, "murmur", "mot", 0), 0);
    }

    #[test]
    fn search_maps_folded_text_back() {
        // Decomposed accent: the letter and its mark are replaced together.
        let replaced = |text: &str, find: &str| {
            let found = matches(text, find);
            replace_ranges(text, &found, "_")
        };
        assert_eq!(replaced("cafe\u{301} noir", "cafe"), "_ noir");
        assert_eq!(replaced("Straße", "strasse"), "_");
        assert_eq!(replaced("Straße", "s"), "_tra_e", "ß goes as a whole");
        assert_eq!(replaced("œuvre Œuvre", "œuvre"), "_ _");
    }

    #[test]
    fn toggle_action_checks_and_unchecks() {
        let mut p = project(&["Bonjour"]);
        assert_eq!(
            apply(&p, &EditOp::ToggleAction { index: 0 }),
            Err(EditError::ActionOutOfRange { index: 0, len: 0 })
        );
        let mut meeting = MeetingInfo::new(p.created);
        meeting.actions = vec![Action::new("Envoyer le plan"), Action::new("Relire")];
        p.meeting = Some(meeting);
        let done = |p: &Project| -> Vec<bool> {
            p.meeting
                .iter()
                .flat_map(|m| m.actions.iter().map(|a| a.done))
                .collect()
        };
        let checked = apply(&p, &EditOp::ToggleAction { index: 1 }).unwrap();
        assert_eq!(done(&checked), [false, true]);
        assert_eq!(
            done(&apply(&checked, &EditOp::ToggleAction { index: 1 }).unwrap()),
            [false, false]
        );
        assert_eq!(
            apply(&p, &EditOp::ToggleAction { index: 2 }),
            Err(EditError::ActionOutOfRange { index: 2, len: 2 })
        );
    }

    #[test]
    fn rename_project_trims_and_ignores_blank() {
        let p = project(&["Bonjour"]);
        let rename = |title: &str| {
            apply(
                &p,
                &EditOp::RenameProject {
                    title: title.into(),
                },
            )
            .unwrap()
        };
        let renamed = rename("  Point produit ");
        assert_eq!(renamed.title, "Point produit");
        assert_eq!(renamed.name, "Point hebdo", "the first name stays");
        assert_eq!(rename(" \n "), p);
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let p = project(&["Un"]);
        let message = apply(&p, &EditOp::Delete { index: 4 })
            .unwrap_err()
            .to_string();
        assert_eq!(
            message,
            "Segment 4 introuvable : la transcription en compte 1."
        );
    }

    #[test]
    fn history_undoes_one_edit_at_a_time() {
        let p0 = project(&["Un", "Deux", "Trois"]);
        let mut history = History::new();
        assert!(history.is_empty());
        assert_eq!(history.undo(&p0), None);
        let p1 = history.apply(&p0, &EditOp::Delete { index: 0 }).unwrap();
        let p2 = history.apply(&p1, &EditOp::Merge { index: 0 }).unwrap();
        assert_eq!(texts(&p2), ["Deux Trois"]);
        assert_eq!(history.len(), 2);
        let back = history.undo(&p2).unwrap();
        assert_eq!(back, p1);
        assert_eq!(history.undo(&back).unwrap(), p0);
        assert_eq!(history.undo(&p0), None);
        // An edit refused, or one that changes no segment, adds no level.
        assert!(history.apply(&p0, &EditOp::Delete { index: 9 }).is_err());
        history.apply(&p0, &EditOp::Shift { ms: 0 }).unwrap();
        let renamed = history
            .apply(
                &p0,
                &EditOp::RenameProject {
                    title: "Autre".into(),
                },
            )
            .unwrap();
        assert!(history.is_empty());
        assert_eq!(renamed.title, "Autre");
    }

    #[test]
    fn undo_gives_back_segments_only() {
        let p0 = project(&["Un", "Deux"]);
        let mut history = History::new();
        let mut p1 = history.apply(&p0, &EditOp::Delete { index: 0 }).unwrap();
        // The report was written after the edit: undoing keeps it.
        p1.summary = Some("Compte rendu écrit depuis.".into());
        p1.title = "Renommé depuis".into();
        let back = history.undo(&p1).unwrap();
        assert_eq!(back.segments, p0.segments);
        assert_eq!(back.summary, p1.summary);
        assert_eq!(back.title, "Renommé depuis");
    }

    #[test]
    fn history_keeps_100_levels_out_of_101_edits() {
        let p0 = project(&["Un"]);
        let mut history = History::new();
        let mut states = vec![p0];
        for _ in 0..101 {
            let next = history
                .apply(&states[states.len() - 1], &EditOp::Shift { ms: 10 })
                .unwrap();
            states.push(next);
        }
        assert_eq!(history.len(), History::MAX);
        let mut current = states[101].clone();
        for expected in states[1..=100].iter().rev() {
            current = history.undo(&current).unwrap();
            assert_eq!(&current, expected);
        }
        // The very first state is out of reach: its level was dropped.
        assert_eq!(history.undo(&current), None);
        assert_eq!(current.segments[0].start, 10);
    }

    #[test]
    fn keystrokes_in_one_segment_make_one_level() {
        let p0 = project(&["Un", "Deux"]);
        let mut history = History::new();
        let type_in = |history: &mut History, p: &Project, index, text: &str| {
            history
                .apply(
                    p,
                    &EditOp::SetText {
                        index,
                        text: text.into(),
                    },
                )
                .unwrap()
        };
        let p1 = type_in(&mut history, &p0, 0, "Une");
        let p2 = type_in(&mut history, &p1, 0, "Une f");
        let p3 = type_in(&mut history, &p2, 0, "Une fois");
        assert_eq!(history.len(), 1);
        // Another segment, then back: each run is its own level.
        let p4 = type_in(&mut history, &p3, 1, "Deux fois");
        let p5 = type_in(&mut history, &p4, 0, "Une fois.");
        assert_eq!(history.len(), 3);
        // The cursor leaves the field: the same segment starts a new level.
        history.end_typing();
        let p6 = type_in(&mut history, &p5, 0, "Une fois !");
        assert_eq!(history.len(), 4);
        let back = history.undo(&p6).unwrap();
        assert_eq!(texts(&back), ["Une fois.", "Deux fois"]);
        let back = history.undo(&back).unwrap();
        let back = history.undo(&back).unwrap();
        assert_eq!(texts(&back), ["Une fois", "Deux"]);
        assert_eq!(history.undo(&back).unwrap(), p0);
        // After an undo, typing in the same segment is a new level again.
        let p1 = type_in(&mut history, &p0, 0, "Une");
        history.undo(&p1).unwrap();
        type_in(&mut history, &p0, 0, "Une");
        assert_eq!(history.len(), 1);
        history.clear();
        assert!(history.is_empty());
    }

    #[test]
    fn marks_become_favorites() {
        let s: Vec<Segment> = [0, 1000, 2000]
            .iter()
            .map(|&d| Segment::new("s", d, d + 900))
            .collect();
        let marked: Vec<bool> = mark(&s, &[1500, -5]).iter().map(|s| s.favorite).collect();
        assert_eq!(marked, [true, true, false]);
        assert!(mark(&[], &[3]).is_empty());
        assert_eq!(mark(&s, &[]), s);
    }

    #[test]
    fn cleans_annotations_repetitions_and_doubles() {
        let to_clean = [
            Segment::new("*Musique*", 0, 500),
            Segment::new("Le le le chat dort.", 500, 1000),
            Segment::new("Le chat dort.", 1000, 1500),
            Segment::new(" le chat dort ", 1500, 2200),
            Segment::new("[rires]", 2200, 2400),
            Segment::new("Nous nous appelons murmur.", 2400, 3000),
        ];
        let cleaned = clean(&to_clean);
        let texts: Vec<&str> = cleaned.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["Le chat dort.", "Nous nous appelons murmur."]);
        assert_eq!((cleaned[0].start, cleaned[0].end), (500, 2200));
        assert!(clean(&[]).is_empty());
    }

    #[test]
    fn repetitions_and_annotations() {
        assert_eq!(collapse_repetitions("très très bien"), "très très bien");
        assert_eq!(collapse_repetitions("euh euh euh euh bon"), "euh bon");
        assert_eq!(
            collapse_repetitions("Oui, oui. OUI d'accord"),
            "Oui, d'accord"
        );
        assert!(is_annotation("*musique*") && is_annotation("[rires]"));
        assert!(!is_annotation("(enfin, presque)") && !is_annotation("*") && !is_annotation(""));
    }

    #[test]
    fn merged_doubles_keep_favorite_and_speaker() {
        let favorite = Segment {
            favorite: true,
            ..Segment::new("Oui.", 0, 100)
        };
        assert!(clean(&[Segment::new("Oui.", 0, 100), favorite])[0].favorite);
        let named = Segment {
            speaker: Some("Claire".into()),
            ..Segment::new(" Bonjour ", 0, 100)
        };
        let cleaned = clean(&[named, Segment::new("bonjour", 100, 300)]);
        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].speaker.as_deref(), Some("Claire"));
        assert_eq!((cleaned[0].text.as_str(), cleaned[0].end), ("Bonjour", 300));
    }
}
