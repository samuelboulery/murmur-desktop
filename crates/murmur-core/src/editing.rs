//! Finishing touches after the merge: favorites from the marks of a
//! meeting, and the automatic cleaning of the text.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::library::Segment;
use crate::text::fold;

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

#[cfg(test)]
mod tests {
    use super::*;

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
