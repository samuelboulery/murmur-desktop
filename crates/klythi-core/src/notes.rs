//! Notebook notes of a meeting, kept as text in the project: one per line,
//! "m:ss  text" with two spaces ("h:mm:ss  text" from one hour on).

use crate::text::{is_newline, trim_spaces};

/// A note at its position in the recorded sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub ms: i64,
    pub text: String,
}

/// A line read back; `ms` is `None` when the line carries no position
/// (notes edited by hand).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedNote {
    pub ms: Option<i64>,
    pub text: String,
}

/// "1:05", or "1:02:05" from one hour on. Rounded to the nearest second.
pub fn clock(ms: i64) -> String {
    let s = (ms.max(0) + 500) / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The notes as text, one per line. `None` without a note.
pub fn to_text(notes: &[Note]) -> Option<String> {
    (!notes.is_empty()).then(|| {
        notes
            .iter()
            .map(|n| format!("{}  {}", clock(n.ms), n.text))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Reads kept notes back, one per non-empty line.
pub fn parse(text: &str) -> Vec<ParsedNote> {
    text.split(is_newline)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let position = line
                .trim_start_matches(' ')
                .split_once(' ')
                .filter(|(_, rest)| !rest.is_empty())
                .and_then(|(head, rest)| Some((position_ms(head)?, rest)));
            match position {
                Some((ms, rest)) => ParsedNote {
                    ms: Some(ms),
                    text: trim_spaces(rest).to_string(),
                },
                None => ParsedNote {
                    ms: None,
                    text: trim_spaces(line).to_string(),
                },
            }
        })
        .collect()
}

/// "m:ss" with free minutes ("75:10", notes from before the hour counter),
/// or "h:mm:ss".
fn position_ms(head: &str) -> Option<i64> {
    let fields: Vec<i64> = head
        .split(':')
        .map(|f| f.parse().ok())
        .collect::<Option<_>>()?;
    let (h, m, s) = match fields[..] {
        [m, s] => (0, m, s),
        [h, m, s] if m < 60 => (h, m, s),
        _ => return None,
    };
    if h < 0 || m < 0 || !(0..60).contains(&s) {
        return None;
    }
    h.checked_mul(3600)?
        .checked_add(m.checked_mul(60)?)?
        .checked_add(s)?
        .checked_mul(1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(ms: i64, text: &str) -> Note {
        Note {
            ms,
            text: text.into(),
        }
    }

    #[test]
    fn clock_rounds_and_switches_to_hours() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(12_000), "0:12");
        assert_eq!(clock(34_400), "0:34");
        assert_eq!(clock(605_000), "10:05");
        assert_eq!(clock(3_599_400), "59:59");
        assert_eq!(clock(3_600_000), "1:00:00");
        assert_eq!(clock(5_592_000), "1:33:12");
        assert_eq!(clock(-40), "0:00");
    }

    #[test]
    fn notes_as_text() {
        let notes = [
            note(65_000, "Budget à revoir"),
            note(5_000, "Tour de table"),
        ];
        assert_eq!(
            to_text(&notes).unwrap(),
            "1:05  Budget à revoir\n0:05  Tour de table"
        );
        assert_eq!(to_text(&[]), None);
        assert_eq!(to_text(&[note(5_592_000, "a")]).unwrap(), "1:33:12  a");
    }

    #[test]
    fn notes_read_back() {
        let read = parse(
            "1:05  Budget\n75:10  Ancien format\n1:33:12  Passé l'heure\n1:75:00  faux\nsans heure",
        );
        let ms: Vec<Option<i64>> = read.iter().map(|n| n.ms).collect();
        assert_eq!(
            ms,
            [Some(65_000), Some(4_510_000), Some(5_592_000), None, None]
        );
        assert_eq!(read[2].text, "Passé l'heure");

        let read = parse(
            "1:05  Budget à revoir\n0:05  Tour de table\nSans heure\n75:03  Fin\n1:99  Faux temps",
        );
        let ms: Vec<Option<i64>> = read.iter().map(|n| n.ms).collect();
        assert_eq!(ms, [Some(65_000), Some(5_000), None, Some(4_503_000), None]);
        let texts: Vec<&str> = read.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Budget à revoir",
                "Tour de table",
                "Sans heure",
                "Fin",
                "1:99  Faux temps"
            ]
        );

        let written = to_text(&[note(252_000, "budget, rien de tranché")]).unwrap();
        assert_eq!(
            parse(&written)[0],
            ParsedNote {
                ms: Some(252_000),
                text: "budget, rien de tranché".into()
            }
        );
    }

    #[test]
    fn odd_lines_stay_text() {
        assert!(parse("").is_empty());
        assert!(parse("\n\n").is_empty());
        let texts = |t: &str| {
            parse(t)
                .into_iter()
                .map(|n| (n.ms, n.text))
                .collect::<Vec<_>>()
        };
        assert_eq!(texts("1:05 "), [(None, "1:05".to_string())]);
        assert_eq!(texts("-1:05  x"), [(None, "-1:05  x".to_string())]);
        assert_eq!(
            texts("99999999999999999:05  x"),
            [(None, "99999999999999999:05  x".to_string())]
        );
        assert_eq!(
            texts("a\r\nb"),
            [(None, "a".to_string()), (None, "b".to_string())]
        );
    }
}
