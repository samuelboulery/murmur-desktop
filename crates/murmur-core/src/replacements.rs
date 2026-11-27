//! The user's replacements, applied to the text of a dictation before it is
//! pasted and to its preview. Ported from `Remplacements.swift`: same rules,
//! same JSON (`[{ "de", "vers" }]`, the `remplacements` key of the Mac's
//! reglages.json).

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::text::{fold, is_newline, trim_spaces};

/// One rule of the personal dictionary (`Remplacement`): `from` becomes `to`
/// in the final text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Replacement {
    #[serde(rename = "de")]
    pub from: String,
    #[serde(rename = "vers")]
    pub to: String,
}

impl Replacement {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

/// Rules at most (`Remplacements.maximum`).
pub const MAX: usize = 200;

/// Hesitations removed from the final text when the user asks for it
/// (`Remplacements.hesitationsFr`): rules towards an empty text like the
/// others. Short and safe: no "ben" nor "bah", which are words elsewhere.
pub const HESITATIONS_FR: [&str; 8] = ["euh", "euhm", "heu", "heum", "hum", "hmm", "mmh", "mmm"];

/// `HESITATIONS_FR` as rules. On the Mac they run before the user's rules.
pub fn hesitations_fr() -> Vec<Replacement> {
    HESITATIONS_FR
        .iter()
        .map(|h| Replacement::new(*h, ""))
        .collect()
}

/// Punctuation dictated in French (`Remplacements.ponctuationFr`), added
/// from a button of the settings. Long phrases first: the first matching
/// rule wins. "point" alone is not there: it is also a noun.
pub const PUNCTUATION_FR: [(&str, &str); 16] = [
    ("point à la ligne", ".\n"),
    ("nouveau paragraphe", "\n\n"),
    ("à la ligne", "\n"),
    ("point d'exclamation", "!"),
    ("point d'interrogation", "?"),
    ("point virgule", ";"),
    ("points de suspension", "…"),
    ("point final", "."),
    ("deux points", ":"),
    ("virgule", ","),
    ("ouvrez les guillemets", "«"),
    ("ouvre les guillemets", "«"),
    ("fermez les guillemets", "»"),
    ("ferme les guillemets", "»"),
    ("ouvrez la parenthèse", "("),
    ("fermez la parenthèse", ")"),
];

/// `PUNCTUATION_FR` as rules.
pub fn punctuation_fr() -> Vec<Replacement> {
    PUNCTUATION_FR
        .iter()
        .map(|(from, to)| Replacement::new(*from, *to))
        .collect()
}

/// Applies the rules (`Remplacements.appliquer`). A whole word or phrase,
/// without case or accents: "elise" finds "Élise", not "Elisabeth". At a
/// given position the first matching rule wins. Replaced text is not read
/// again: a to b then b to c gives b, never c. `to` is inserted as it is.
///
/// A rule towards an empty text removes its match and the gap is closed; a
/// rule towards punctuation triggers French typography on the whole text.
// ponytail: character by character, O(text x rules), as on the Mac: wide
// enough for a dictation and 200 rules.
// ponytail: `fold` also folds fullwidth forms, which the Mac does not here;
// a fullwidth "ＡＢＣ" would match a rule "abc".
pub fn apply(rules: &[Replacement], text: &str) -> String {
    let active: Vec<(Vec<char>, &str)> = rules
        .iter()
        .filter_map(|rule| {
            let pattern: Vec<char> = fold(rule.from.trim()).chars().collect();
            (!pattern.is_empty()).then_some((pattern, rule.to.as_str()))
        })
        .collect();
    if active.is_empty() {
        return text.to_string();
    }
    let source = clusters(text);
    // One source character, its folded form (sometimes longer: "ß" is "ss").
    let folded: Vec<String> = source.iter().map(|c| fold(c)).collect();
    let is_word = |k: usize| {
        source
            .get(k)
            .and_then(|c| c.chars().next())
            .is_some_and(|c| c.is_alphabetic() || c.is_numeric())
    };
    let mut out = String::with_capacity(text.len());
    let (mut removed, mut punctuated) = (false, false);
    let mut i = 0;
    while i < source.len() {
        let found = if i > 0 && is_word(i - 1) {
            None
        } else {
            matching(&active, &folded, i).filter(|(length, _)| !is_word(i + length))
        };
        match found {
            Some((length, to)) => {
                out.push_str(to);
                removed |= to.is_empty();
                punctuated |= is_punctuation(to);
                i += length;
            }
            None => {
                out.push_str(source[i]);
                i += 1;
            }
        }
    }
    if removed {
        out = close_gaps(&out);
    }
    if punctuated {
        typeset(&out)
    } else {
        out
    }
}

/// Adds the imported rules after the existing ones (`Remplacements.fusionner`);
/// a rule whose `from` already exists (without case or accents) is dropped,
/// the existing one wins. Returns the rules and the number dropped.
pub fn merge(existing: &[Replacement], imported: &[Replacement]) -> (Vec<Replacement>, usize) {
    let key = |rule: &Replacement| fold(rule.from.trim());
    let mut seen: Vec<String> = existing.iter().map(key).collect();
    let mut rules = existing.to_vec();
    let mut dropped = 0;
    for rule in imported {
        let k = key(rule);
        if seen.contains(&k) {
            dropped += 1;
        } else {
            seen.push(k);
            rules.push(rule.clone());
        }
    }
    (rules, dropped)
}

/// Largest file `parse_import` reads: 200 rules are a few kilobytes, so this
/// only stops a wrong file (a recording, a database) from being read whole.
pub const MAX_IMPORT_BYTES: usize = 1024 * 1024;

/// What `parse_import` read: the rules, and the 1-based numbers of the lines
/// (CSV) or entries (JSON) that were not a rule: not two columns, or an empty
/// `from`. Nothing is dropped without being listed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Import {
    pub rules: Vec<Replacement>,
    pub invalid: Vec<usize>,
}

impl Import {
    fn add(&mut self, number: usize, from: String, to: String) {
        if from.trim().is_empty() {
            self.invalid.push(number);
        } else {
            self.rules.push(Replacement { from, to });
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("the file is {0} bytes, {MAX_IMPORT_BYTES} at most")]
    TooLarge(usize),
    #[error("the file is not UTF-8 text")]
    NotUtf8,
    #[error("a JSON array of rules {{ \"de\", \"vers\" }} is expected")]
    BadJson,
}

/// Reads a list of rules (`Remplacements.importer`): a JSON array of
/// `{ "de", "vers" }` when `name` ends in ".json", otherwise a CSV of two
/// columns, separated by a tab, a semicolon or a comma (guessed for each
/// line), double quotes allowed, a "de,vers" header line skipped. A byte
/// order mark and blank lines are ignored. Unlike the Mac, which refuses the
/// whole file at its first bad line, a bad line is listed in `invalid` and
/// the others are read.
pub fn parse_import(bytes: &[u8], name: &str) -> Result<Import, ImportError> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge(bytes.len()));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotUtf8)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut import = Import::default();
    if name.to_lowercase().ends_with(".json") {
        #[derive(Deserialize)]
        struct Entry {
            #[serde(alias = "from")]
            de: String,
            #[serde(alias = "to")]
            vers: String,
        }
        let entries: Vec<Entry> = serde_json::from_str(text).map_err(|_| ImportError::BadJson)?;
        for (i, entry) in entries.into_iter().enumerate() {
            import.add(i + 1, entry.de, entry.vers);
        }
        return Ok(import);
    }
    let mut first = true;
    for (i, line) in crate::text::lines(text).into_iter().enumerate() {
        let mut fields = csv_columns(line);
        if fields.iter().all(|f| f.is_empty()) {
            continue;
        }
        let is_first = std::mem::replace(&mut first, false);
        if is_first && fields.len() == 2 && fold(&fields[0]) == "de" && fold(&fields[1]) == "vers" {
            continue;
        }
        if fields.len() != 2 {
            import.invalid.push(i + 1);
            continue;
        }
        let to = fields.pop().unwrap_or_default();
        let from = fields.pop().unwrap_or_default();
        import.add(i + 1, from, to);
    }
    Ok(import)
}

/// One CSV line into its trimmed columns (`Remplacements.colonnesCSV`): the
/// separator is a tab if the line has one, else a semicolon, else a comma;
/// a doubled quote inside quotes is a quote.
fn csv_columns(line: &str) -> Vec<String> {
    let separator = if line.contains('\t') {
        '\t'
    } else if line.contains(';') {
        ';'
    } else {
        ','
    };
    let (mut fields, mut current, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if quoted && chars.peek() == Some(&'"') {
                current.push('"');
                chars.next();
            } else {
                quoted = !quoted;
            }
        } else if c == separator && !quoted {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields.iter().map(|f| trim_spaces(f).to_string()).collect()
}

/// The rules as the Mac exports them (`Remplacements.exporter`): the JSON
/// of its `remplacements` key, as Swift's `JSONEncoder` writes it pretty
/// printed with sorted keys (` : ` after a key, "/" escaped), so that either
/// app reads the other's file and the files are identical.
pub fn export_json(rules: &[Replacement]) -> String {
    let quote = |s: &str| {
        // serde_json never fails on a string; Swift escapes "/" as well.
        serde_json::to_string(s)
            .unwrap_or_else(|_| "\"\"".to_string())
            .replace('/', "\\/")
    };
    let entries: Vec<String> = rules
        .iter()
        .map(|r| {
            format!(
                "  {{\n    \"de\" : {},\n    \"vers\" : {}\n  }}",
                quote(&r.from),
                quote(&r.to)
            )
        })
        .collect();
    if entries.is_empty() {
        "[\n\n]".to_string()
    } else {
        format!("[\n{}\n]", entries.join(",\n"))
    }
}

/// A base character with the combining accents that follow it, where Swift
/// sees one `Character`.
// ponytail: combining diacritics only (U+0300 to U+036F), not full grapheme
// segmentation; the other clusters hold no letter a rule could match.
fn clusters(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if i > start && !('\u{0300}'..='\u{036F}').contains(&c) {
            out.push(&text[start..i]);
            start = i;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// First rule whose folded pattern covers whole characters from `i`: its
/// length in source characters and its replacement.
fn matching<'a>(
    rules: &[(Vec<char>, &'a str)],
    folded: &[String],
    i: usize,
) -> Option<(usize, &'a str)> {
    rules.iter().find_map(|(pattern, to)| {
        let mut read: Vec<char> = Vec::with_capacity(pattern.len());
        let mut k = i;
        while read.len() < pattern.len() && k < folded.len() {
            read.extend(folded[k].chars());
            k += 1;
        }
        (read == *pattern).then_some((k - i, *to))
    })
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("literal pattern is valid")
}

static PUNCTUATION_ONLY: Lazy<Regex> =
    Lazy::new(|| regex(r"^[\p{P}\n\r\x0B\x0C\u{85}\u{2028}\u{2029} ]+$"));

fn is_punctuation(to: &str) -> bool {
    PUNCTUATION_ONLY.is_match(to)
}

/// What a removal leaves: doubled spaces, a space before a final punctuation
/// or at an edge of the text, two punctuation marks in a row.
static GAPS: Lazy<[(Regex, &str); 3]> = Lazy::new(|| {
    [
        (regex(" {2,}"), " "),
        (regex(" +([.,…])"), "$1"),
        // The Mac drops each mark followed by another one (a lookahead);
        // keeping the last of a run is the same thing.
        (regex("(?:[,;:] *)+([,;:])"), "$1"),
    ]
});

fn close_gaps(text: &str) -> String {
    trim_spaces(&replace_all(text, &GAPS[..])).to_string()
}

/// French typography after a dictated punctuation (`typographier`), in the
/// order of the Mac. The two steps the Mac writes with a lookahead are
/// `space_after_opening` and the consuming form of the step after it.
static BEFORE_OPENING: Lazy<[(Regex, &str); 5]> = Lazy::new(|| {
    [
        (regex("([.,;:!?…])( *[.,])+"), "$1"),
        (regex(" +([,.…)])"), "$1"),
        (regex(r"[ \t]*\n[ \t]*"), "\n"),
        (regex(r"([^\s«(])([;:!?»])"), "$1 $2"),
        (regex("([«(]) *"), "$1"),
    ]
});
static AFTER_OPENING: Lazy<[(Regex, &str); 2]> = Lazy::new(|| {
    [
        // The second character is never one the first group takes, so
        // consuming it changes nothing to the matches that follow.
        (regex(r"([,;:!?…»)])([^\s,.;:!?…»)])"), "$1 $2"),
        (regex(" {2,}"), " "),
    ]
});

fn replace_all(text: &str, steps: &[(Regex, &str)]) -> String {
    steps.iter().fold(text.to_string(), |t, (pattern, with)| {
        pattern.replace_all(&t, *with).into_owned()
    })
}

/// A space after each "«" that touches what follows.
fn space_after_opening(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '«' && chars.peek().is_some_and(|next| !next.is_whitespace()) {
            out.push(' ');
        }
    }
    out
}

/// Nothing before , . … ) nor around a line break, a space before ; : ! ? »,
/// after « and (, punctuation doubled by the engine removed, a capital after
/// the end of a sentence or a line break.
// ponytail: applied to the whole text of the dictation, as on the Mac: a
// time "17:30" dictated with it would take a space before ":".
fn typeset(text: &str) -> String {
    let spaced = replace_all(
        &space_after_opening(&replace_all(text, &BEFORE_OPENING[..])),
        &AFTER_OPENING[..],
    );
    let mut out = String::with_capacity(spaced.len());
    // The engine already puts the capital at the head of the dictation.
    let mut capital = false;
    for c in spaced.chars() {
        if capital && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            capital = false;
            continue;
        }
        if c.is_alphabetic() || c.is_numeric() {
            capital = false;
        }
        if matches!(c, '.' | '!' | '?' | '…') || is_newline(c) {
            capital = true;
        }
        out.push(c);
    }
    trim_spaces(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(from: &str, to: &str) -> Replacement {
        Replacement::new(from, to)
    }

    /// The cases of `Remplacements.verifier`, in its order.
    #[test]
    fn cases_of_the_mac() {
        let cases: Vec<(Vec<Replacement>, &str, &str, &str)> = vec![
            (vec![rule("cloude", "Claude")], "bonjour cloude", "bonjour Claude", "plain word"),
            (vec![rule("cloude", "Claude")], "Cloude.", "Claude.", "case and touching punctuation"),
            (vec![rule("elise", "Élyse")], "Élise est là", "Élyse est là", "accents ignored"),
            (vec![rule("cloude", "X")], "cloudement", "cloudement", "whole word only"),
            (vec![rule("mp", "X")], "mp3 et mp", "mp3 et X", "a touching digit is the same word"),
            (vec![rule("point virgule", ";")], "a point virgule b", "a ; b", "phrase"),
            (vec![rule("a b", "X"), rule("a", "Y")], "a b a", "X Y", "first rule wins"),
            (vec![rule("a", "b"), rule("b", "c")], "a", "b", "no second reading"),
            (vec![rule("  ", "X")], "a  b", "a  b", "empty rule ignored"),
            (vec![], "inchangé", "inchangé", "no rule"),
            (hesitations_fr(), "euh bonjour, hum, ça va", "bonjour, ça va", "hesitations removed"),
            (vec![rule("x", "")], "a, x, b", "a, b", "doubled punctuation closed"),
            (hesitations_fr(), "Euh… bien", "… bien", "hesitation at the head, case and ellipsis"),
            (hesitations_fr(), "le benjamin bahut", "le benjamin bahut", "words starting alike kept"),
            (vec![rule("stras", "X")], "Straße x", "Straße x", "ß folded to ss is not cut in two"),
            (vec![rule("strasse", "rue")], "Straße x", "rue x", "ß folded to ss, whole character covered"),
            (vec![rule("l'api", "l'API")], "j'appelle l'api.", "j'appelle l'API.", "apostrophe"),
            (vec![rule("euh", "")], "alors euh on y va euh.", "alors on y va.", "gap closed"),
            (
                vec![rule("sous-titrage ST' 501", "")],
                "Sous-titrage ST' 501 Bonjour",
                "Bonjour",
                "ignored segment at the head",
            ),
            (vec![rule("a", "b")], "a  b", "b  b", "without removal, spaces untouched"),
            (
                punctuation_fr(),
                "Bonjour, je suis en retard. point à la ligne tu peux commencer sans moi point d'exclamation",
                "Bonjour, je suis en retard.\nTu peux commencer sans moi !",
                "dictated punctuation, doubled dot removed",
            ),
            (
                punctuation_fr(),
                "bonjour virgule ça va point d'interrogation",
                "bonjour, ça va ?",
                "comma and question",
            ),
            (
                punctuation_fr(),
                "il dit ouvrez les guillemets oui fermez les guillemets point virgule ensuite",
                "il dit « oui » ; ensuite",
                "quotation marks and semicolon",
            ),
            (punctuation_fr(), "fin nouveau paragraphe suite", "fin\n\nSuite", "paragraph"),
            (
                punctuation_fr(),
                "le point de vue est bon",
                "le point de vue est bon",
                "point alone never replaced",
            ),
        ];
        for (rules, text, expected, name) in cases {
            assert_eq!(apply(&rules, text), expected, "{name}");
        }
    }

    #[test]
    fn decomposed_accents_are_one_character() {
        // "Élise" written E + combining acute: matched whole, mark included.
        assert_eq!(
            apply(&[rule("elise", "Élyse")], "E\u{301}lise est là"),
            "Élyse est là"
        );
        assert_eq!(apply(&[rule("cafe", "thé")], "un cafe\u{301}."), "un thé.");
    }

    #[test]
    fn typography_steps_written_without_lookahead() {
        // Each mark followed by another one goes, the last of the run stays.
        assert_eq!(apply(&[rule("x", "")], "a, x; x: b"), "a: b");
        // Every "«" that touches what follows takes its space.
        assert_eq!(space_after_opening("««a « b"), "« « a « b");
        // A mark takes a space before a word, not before another mark.
        assert_eq!(
            apply(&[rule("virgule", ",")], "un virgule deux"),
            "un, deux"
        );
        assert_eq!(apply(&[rule("stop", ".")], "fin stop suite"), "fin. Suite");
    }

    #[test]
    fn json_of_the_mac() {
        let rules: Vec<Replacement> = serde_json::from_str(
            r#"[{"de":"cloude","vers":"Claude"},{"de":"point virgule","vers":";"}]"#,
        )
        .unwrap();
        assert_eq!(
            rules,
            [rule("cloude", "Claude"), rule("point virgule", ";")]
        );
        assert_eq!(
            serde_json::to_string(&rules).unwrap(),
            r#"[{"de":"cloude","vers":"Claude"},{"de":"point virgule","vers":";"}]"#
        );
        assert!(serde_json::from_str::<Vec<Replacement>>(r#"{"de":"a"}"#).is_err());
    }

    #[test]
    fn merge_keeps_the_existing_rule() {
        let (rules, dropped) = merge(
            &[rule("Élise", "Élyse")],
            &[rule("elise", "X"), rule("mp", "MP")],
        );
        assert_eq!(rules, [rule("Élise", "Élyse"), rule("mp", "MP")]);
        assert_eq!(dropped, 1);
    }

    #[test]
    fn provided_lists() {
        assert_eq!(hesitations_fr().len(), 8);
        assert!(hesitations_fr().iter().all(|r| r.to.is_empty()));
        assert_eq!(punctuation_fr().len(), 16);
        assert!(punctuation_fr().len() <= MAX);
    }

    fn imported(text: &str, name: &str) -> Import {
        parse_import(text.as_bytes(), name).unwrap()
    }

    #[test]
    fn csv_reads_separators_quotes_header_bom_and_blank_lines() {
        // The Mac's own check, plus a byte order mark and a CRLF.
        let csv = "\u{FEFF}de,vers\r\nalpha,Alpha\r\n\r\n\"a, b\";\"x \"\"y\"\"\"\r\n";
        assert_eq!(
            imported(csv, "d.csv"),
            Import {
                rules: vec![rule("alpha", "Alpha"), rule("a, b", "x \"y\"")],
                invalid: vec![],
            }
        );
        assert_eq!(
            imported("beta\tBeta", "d.txt").rules,
            [rule("beta", "Beta")]
        );
        // The header is only skipped on the first line, in any case.
        assert_eq!(
            imported("DE;Vers\nde,vers", "d.csv").rules,
            [rule("de", "vers")]
        );
    }

    #[test]
    fn bad_lines_are_listed_not_swallowed() {
        let import = imported("a,b,c\nok,Ok\n ,x\nlonely\n", "d.csv");
        assert_eq!(import.rules, [rule("ok", "Ok")]);
        assert_eq!(import.invalid, [1, 3, 4]);
    }

    #[test]
    fn json_reads_both_key_spellings_and_lists_empty_sources() {
        let json = r#"[{"de":"a","vers":"b"},{"from":"c","to":"d"},{"de":" ","vers":"x"}]"#;
        let import = imported(json, "D.JSON");
        assert_eq!(import.rules, [rule("a", "b"), rule("c", "d")]);
        assert_eq!(import.invalid, [3]);
        assert_eq!(
            parse_import(br#"{"de":"a"}"#, "d.json"),
            Err(ImportError::BadJson)
        );
    }

    #[test]
    fn the_input_is_bounded_and_must_be_text() {
        let big = vec![b'a'; MAX_IMPORT_BYTES + 1];
        assert_eq!(
            parse_import(&big, "d.csv"),
            Err(ImportError::TooLarge(MAX_IMPORT_BYTES + 1))
        );
        assert_eq!(
            parse_import(&[0xFF, 0xFE, 0x00], "d.csv"),
            Err(ImportError::NotUtf8)
        );
        assert_eq!(imported("", "d.csv"), Import::default());
    }

    #[test]
    fn export_is_what_swift_writes_and_reads_back() {
        let rules = vec![rule("alpha", "A/\"B\""), rule("é", "line\nbreak")];
        let json = export_json(&rules);
        assert_eq!(
            json,
            "[\n  {\n    \"de\" : \"alpha\",\n    \"vers\" : \"A\\/\\\"B\\\"\"\n  },\n  {\n    \"de\" : \"é\",\n    \"vers\" : \"line\\nbreak\"\n  }\n]"
        );
        assert_eq!(imported(&json, "d.json").rules, rules);
        assert_eq!(export_json(&[]), "[\n\n]");
    }
}
