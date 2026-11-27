//! Text helpers shared by the modules: folding, line splitting and the
//! trimming rules of the Swift code this crate is ported from.

use std::cmp::Ordering;

/// A base letter followed by the accented forms folded onto it. Lowercase
/// only: folding lowers the text first. Letters without a canonical
/// decomposition (œ, ø, ł, ı) stay as they are, as on the Mac.
const ACCENT_CLASSES: &[&str] = &[
    "aàáâãäåāăą",
    "cçćĉċč",
    "dď",
    "eèéêëēĕėęě",
    "gĝğġģ",
    "hĥ",
    "iìíîïĩīĭį",
    "jĵ",
    "kķ",
    "lĺļľ",
    "nñńņňǹ",
    "oòóôõöōŏő",
    "rŕŗř",
    "sśŝşšș",
    "tţťț",
    "uùúûüũūŭůűų",
    "wŵẁẃẅ",
    "yýÿŷỳ",
    "zźżž",
];

/// Text without case, accents or width variants: "Été" and "ete" are equal.
/// Decomposed text (a letter followed by combining marks) folds the same way.
// ponytail: a table of common European letters, not full Unicode
// normalization; widen the table if another script needs searching.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let c = match c {
            // Fullwidth forms sit at a fixed distance from ASCII.
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        };
        for lower in c.to_lowercase() {
            match lower {
                '\u{0300}'..='\u{036F}' => {}
                'ß' => out.push_str("ss"),
                l if l.is_ascii() => out.push(l),
                l => out.push(unaccent(l)),
            }
        }
    }
    out
}

fn unaccent(c: char) -> char {
    ACCENT_CLASSES
        .iter()
        .find(|class| class.chars().skip(1).any(|accented| accented == c))
        .and_then(|class| class.chars().next())
        .unwrap_or(c)
}

/// Order for titles and tags: folded, with runs of digits compared as
/// numbers ("Point 2" before "Point 10").
// ponytail: stands in for Foundation's localizedStandardCompare; a real
// collator if titles in non-Latin scripts sort badly.
pub(crate) fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (fa, fb) = (fold(a), fold(b));
    let (mut x, mut y) = (fa.as_str(), fb.as_str());
    loop {
        let (Some(cx), Some(cy)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if cx.is_ascii_digit() && cy.is_ascii_digit() {
            let (nx, rest_x) = split_digits(x);
            let (ny, rest_y) = split_digits(y);
            let (tx, ty) = (nx.trim_start_matches('0'), ny.trim_start_matches('0'));
            let order = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
            if order != Ordering::Equal {
                return order;
            }
            (x, y) = (rest_x, rest_y);
        } else if cx != cy {
            return cx.cmp(&cy);
        } else {
            (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]);
        }
    }
}

fn split_digits(s: &str) -> (&str, &str) {
    s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()))
}

/// Line breaks as Swift's `Character.isNewline` sees them.
pub(crate) fn is_newline(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Foundation's `.whitespaces`: spaces and tabs, no line break.
pub(crate) fn is_space(c: char) -> bool {
    c.is_whitespace() && !is_newline(c)
}

pub(crate) fn trim_spaces(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// Lines of a text, empty ones kept; "\r\n" is a single break.
pub(crate) fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !is_newline(c) {
            continue;
        }
        out.push(&text[start..i]);
        start = i + c.len_utf8();
        if c == '\r' {
            if let Some(&(j, '\n')) = chars.peek() {
                chars.next();
                start = j + 1;
            }
        }
    }
    out.push(&text[start..]);
    out
}

/// The first `n` characters.
pub(crate) fn prefix(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// Lowercase words of a text, cut at anything that is not a letter.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        // A combining mark belongs to its letter: decomposed text is not cut.
        .split(|c: char| !c.is_alphabetic() && !('\u{0300}'..='\u{036F}').contains(&c))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// True when a bullet or a line only says there is nothing ("Rien",
/// "Aucune action décidée"): four words at most, starting with one of these.
pub(crate) fn says_nothing(words: &[String]) -> bool {
    words.len() <= 4
        && words
            .first()
            .is_some_and(|w| ["rien", "aucun", "aucune"].contains(&w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_accents_and_width() {
        assert_eq!(fold("Été"), "ete");
        assert_eq!(fold("e\u{301}te\u{301}"), "ete");
        assert_eq!(fold("ＡＢＣ"), "abc");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("ŒUVRE"), "œuvre");
        assert_eq!(fold("Łódź"), "łodz");
    }

    #[test]
    fn natural_order() {
        let mut titles = vec!["Point 10", "point 2", "Été", "budget", "Client X"];
        titles.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(titles, ["budget", "Client X", "Été", "point 2", "Point 10"]);
    }

    #[test]
    fn splits_lines_like_swift() {
        assert_eq!(lines("a\r\nb\n\nc"), ["a", "b", "", "c"]);
        assert_eq!(lines(""), [""]);
        assert_eq!(lines("a\n"), ["a", ""]);
    }

    #[test]
    fn prefix_counts_characters() {
        assert_eq!(prefix("été chaud", 3), "été");
        assert_eq!(prefix("ab", 5), "ab");
    }
}
