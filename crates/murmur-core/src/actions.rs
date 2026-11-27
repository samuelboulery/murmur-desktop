//! Actions of a meeting: read from the "Actions" part of the report, kept
//! with their checkbox, and renamed along with a numbered voice.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::library::{Action, Project};
use crate::text::{is_space, lines, says_nothing, trim_spaces, words};

/// Title of the part the actions are read from (`summary::ACTIONS_TITLE`).
const TITLE: &str = "actions";

/// Prefix of a numbered voice ("Intervenant 3"), set by the diarisation.
pub const SPEAKER_PREFIX: &str = "Intervenant";

/// A bullet at the start of a line: "•", "-", "*", long dashes, numbers.
pub(crate) static BULLET: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([•\-*\u{2013}\u{2014}]\s+|•|\d+[.)]\s+)").expect("literal pattern is valid")
});

static DIGIT: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d").expect("literal pattern is valid"));

/// Without what surrounds a part title: "## Actions :", "**Actions**".
pub(crate) fn trim_title_edges(text: &str) -> &str {
    text.trim_matches(|c: char| "#*_:".contains(c) || is_space(c))
}

/// A report cut around its "Actions" part.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ActionSplit {
    /// What comes before the part; the whole text when there is no part.
    pub before: String,
    pub actions: Vec<String>,
    /// What follows the part.
    pub after: String,
}

/// Cuts the report around its "Actions" part: the bulleted lines under a
/// line "Actions" (also "Actions :", "## Actions", "**Actions**"), up to the
/// next part or the end. "Rien" or "Aucune" under the part: no action.
// ponytail: only the French title "Actions" is known and "Rien" is guessed
// from the first words; ask the model for structured output if reports in
// other languages or shapes need it.
pub fn split(report: &str) -> ActionSplit {
    let all = lines(report);
    let mut actions = Vec::new();
    let mut title = None;
    let mut next = all.len();
    for (rank, raw) in all.iter().enumerate() {
        let line = trim_spaces(raw);
        if line.is_empty() {
            continue;
        }
        if title.is_none() {
            if trim_title_edges(line).to_lowercase() == TITLE {
                title = Some(rank);
            }
            continue;
        }
        // A line without a bullet closes the part: the next part, "Rien",
        // a closing remark.
        let Some(bullet) = BULLET.find(line) else {
            next = rank;
            break;
        };
        let text = trim_spaces(&line[bullet.end()..]);
        let found = words(text);
        if found.is_empty() || says_nothing(&found) {
            continue;
        }
        actions.push(text.to_string());
    }
    let Some(title) = title else {
        return ActionSplit {
            before: report.to_string(),
            ..ActionSplit::default()
        };
    };
    let join = |part: &[&str]| part.join("\n").trim().to_string();
    ActionSplit {
        before: join(&all[..title]),
        actions,
        after: join(&all[next..]),
    }
}

/// The actions of the report.
pub fn extract(report: &str) -> Vec<String> {
    split(report).actions
}

/// The list of a report made again: the new actions, "done" kept for an
/// identical text, and its reminder too.
pub fn replace<S: AsRef<str>>(old: &[Action], texts: &[S]) -> Vec<Action> {
    texts
        .iter()
        .map(|text| {
            let text = text.as_ref();
            Action {
                text: text.to_string(),
                done: old.iter().any(|a| a.text == text && a.done),
                reminder: old
                    .iter()
                    .filter(|a| a.text == text)
                    .find_map(|a| a.reminder.clone()),
            }
        })
        .collect()
}

/// Replaces `old` by `new` in a text, without case, except where a digit
/// follows: renaming "Intervenant 1" leaves "Intervenant 12" alone.
pub fn rename_in_text(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return text.to_string();
    }
    let Ok(pattern) = Regex::new(&format!("(?i){}", regex::escape(old))) else {
        // An escaped literal always compiles, short of the size limit.
        return text.to_string();
    };
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut from = 0;
    // The regex crate has no lookahead: the digit is checked by hand, and a
    // refused match is searched again one character further.
    while let Some(found) = pattern.find_at(text, from) {
        if DIGIT.is_match(&text[found.end()..]) {
            from = found.start()
                + text[found.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            continue;
        }
        out.push_str(&text[copied..found.start()]);
        out.push_str(new);
        copied = found.end();
        from = found.end();
    }
    out.push_str(&text[copied..]);
    out
}

/// Renames a speaker everywhere in the segments; towards a name already
/// there, the two become one. A numbered voice ("Intervenant 4") also takes
/// its name in the report and in the actions, which quote it. Returns
/// `false` when there is nothing to do (empty or same name).
pub fn rename_speaker(project: &mut Project, old: &str, new: &str) -> bool {
    let name = new.trim();
    if name.is_empty() || name == old {
        return false;
    }
    for segment in &mut project.segments {
        if segment.speaker.as_deref() == Some(old) {
            segment.speaker = Some(name.to_string());
        }
    }
    if old.starts_with(&format!("{SPEAKER_PREFIX} ")) {
        if let Some(summary) = &mut project.summary {
            *summary = rename_in_text(summary, old, name);
        }
        if let Some(meeting) = &mut project.meeting {
            for action in &mut meeting.actions {
                action.text = rename_in_text(&action.text, old, name);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{MeetingInfo, Segment};
    use chrono::{TimeZone, Utc};

    const REPORT: &str = "Résumé\n• Budget 2027 passé en revue\n\nDécisions\n• Budget validé\n\nActions\n• Léa envoie le devis\n- Hugo : relancer le client\n* Réserver la salle\n1. Publier le compte rendu\n2) Mettre à jour le tableau\n\nSuite\n• Hors sujet";

    #[test]
    fn bullets_under_the_actions_title() {
        assert_eq!(
            extract(REPORT),
            [
                "Léa envoie le devis",
                "Hugo : relancer le client",
                "Réserver la salle",
                "Publier le compte rendu",
                "Mettre à jour le tableau"
            ]
        );
        let cut = split(REPORT);
        assert_eq!(
            cut.before,
            "Résumé\n• Budget 2027 passé en revue\n\nDécisions\n• Budget validé"
        );
        assert_eq!(cut.after, "Suite\n• Hors sujet");
    }

    #[test]
    fn title_spellings() {
        for title in [
            "Actions :",
            "Actions\u{00A0}:",
            "## Actions",
            "**Actions**",
            "  actions  ",
            "### **Actions :**",
        ] {
            let report = format!(
                "Décisions\nRien\n{title}\n•Une chose\n  \u{2013} Deux choses\n**Suite**\n* Autre"
            );
            assert_eq!(
                extract(&report),
                ["Une chose", "Deux choses"],
                "title {title:?}"
            );
        }
    }

    #[test]
    fn no_action() {
        for empty in [
            "Actions\nRien",
            "Actions\n• Rien",
            "Actions\n- Aucune.",
            "Actions\n• Aucune action décidée",
            "Actions\n",
            "Actions\nRien\n\nDécisions\n• Budget validé",
            "Décisions\n• Budget validé",
            "• Actions à venir\n• Une chose",
            "",
        ] {
            assert!(extract(empty).is_empty(), "in {empty:?}");
        }
        // A real action that starts with "Aucun" is kept.
        assert_eq!(
            extract("Actions\n• Aucun retard sur le lot 2 : Léa prévient"),
            ["Aucun retard sur le lot 2 : Léa prévient"]
        );
    }

    #[test]
    fn split_without_part_or_at_the_end() {
        let without = split("Décisions\n• Budget validé");
        assert_eq!(without.before, "Décisions\n• Budget validé");
        assert!(without.actions.is_empty() && without.after.is_empty());
        let end = split("Résumé\n• Un point\nActions\n• Une chose\n");
        assert_eq!(end.before, "Résumé\n• Un point");
        assert_eq!(end.actions, ["Une chose"]);
        assert!(end.after.is_empty());
        let windows = split("Résumé\r\n• Un point\r\nActions\r\n• Une chose\r\nSuite");
        assert_eq!(
            (windows.before.as_str(), windows.after.as_str()),
            ("Résumé\n• Un point", "Suite")
        );
    }

    #[test]
    fn redone_list_keeps_done_and_reminder() {
        let done = Action {
            done: true,
            ..Action::new("a")
        };
        let sent = Action {
            reminder: Some("r1".into()),
            ..Action::new("b")
        };
        assert_eq!(
            replace(&[done.clone(), sent.clone()], &["b", "a", "c"]),
            [sent, done, Action::new("c")]
        );
        assert!(replace::<&str>(&[Action::new("a")], &[]).is_empty());
    }

    #[test]
    fn renaming_a_numbered_voice_reaches_report_and_actions() {
        let start = Utc.with_ymd_and_hms(2026, 11, 21, 14, 0, 0).unwrap();
        let mut project = Project::new("Voix", "fr", start);
        project.segments = vec![
            Segment {
                speaker: Some("Intervenant 1".into()),
                ..Segment::new("Bonjour", 0, 900)
            },
            Segment {
                speaker: Some("Intervenant 12".into()),
                ..Segment::new("Salut", 900, 1500)
            },
        ];
        project.summary = Some(
            "Actions\n• Intervenant 1 : relancer les écoles\n• l'intervenant 12 attend".into(),
        );
        let mut meeting = MeetingInfo::new(start);
        meeting.actions = vec![Action::new("Intervenant 1 : relancer les écoles")];
        project.meeting = Some(meeting);

        assert!(rename_speaker(&mut project, "Intervenant 1", " Loïc "));
        let speakers: Vec<&str> = project
            .segments
            .iter()
            .filter_map(|s| s.speaker.as_deref())
            .collect();
        assert_eq!(speakers, ["Loïc", "Intervenant 12"]);
        assert_eq!(
            project.summary.as_deref().unwrap(),
            "Actions\n• Loïc : relancer les écoles\n• l'intervenant 12 attend"
        );
        assert_eq!(
            project.meeting.as_ref().unwrap().actions[0].text,
            "Loïc : relancer les écoles"
        );

        // A name given by hand is not searched in the report.
        project.summary = Some("Loïc parle".into());
        assert!(rename_speaker(&mut project, "Loïc", "Léa"));
        assert_eq!(project.summary.as_deref().unwrap(), "Loïc parle");
        assert!(!rename_speaker(&mut project, "Léa", "  "));
        assert!(!rename_speaker(&mut project, "Léa", "Léa"));
    }

    #[test]
    fn rename_in_text_edges() {
        assert_eq!(
            rename_in_text(
                "INTERVENANT 2, intervenant 2 et Intervenant 21",
                "Intervenant 2",
                "Zoé"
            ),
            "Zoé, Zoé et Intervenant 21"
        );
        assert_eq!(rename_in_text("a.b a+b axb", "a.b", "$1"), "$1 a+b axb");
        assert_eq!(rename_in_text("aaa1", "a", "b"), "bba1");
        assert_eq!(rename_in_text("texte", "", "x"), "texte");
    }
}
