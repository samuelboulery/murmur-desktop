//! Export of a transcription (txt, md, srt, vtt, csv, html, json, custom
//! lines), the Markdown report of a meeting, and writing without ever
//! replacing a file.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::library::{DetailedSegment, MeetingInfo, Project, Segment};
use crate::text::is_newline;

/// Export formats, with the raw values of the Mac app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Txt,
    Srt,
    Vtt,
    Json,
    Md,
    Csv,
    Html,
    /// One line per segment from `ExportOptions::template`; written as `.txt`.
    #[serde(rename = "perso")]
    Custom,
}

impl Format {
    /// File extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Txt | Format::Custom => "txt",
            Format::Srt => "srt",
            Format::Vtt => "vtt",
            Format::Json => "json",
            Format::Md => "md",
            Format::Csv => "csv",
            Format::Html => "html",
        }
    }
}

/// Default line of the custom format.
pub const DEFAULT_TEMPLATE: &str = "[{debut}] {texte}";
/// Fields of the custom format, in the order of the help menu.
pub const TEMPLATE_FIELDS: [&str; 6] = ["numero", "debut", "fin", "duree", "texte", "personne"];
/// Upper bound of `ExportOptions::chars_per_line`.
pub const MAX_CHARS_PER_LINE: usize = 200;
/// A longer template is refused on read.
pub const MAX_TEMPLATE_LENGTH: usize = 500;

/// Layout options. The defaults give the plain exports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawOptions")]
pub struct ExportOptions {
    /// Documents (txt, md, html): one line per segment, with its start.
    #[serde(rename = "horodatage")]
    pub timestamps: bool,
    /// With `timestamps`: start and end.
    #[serde(rename = "heureDeFin")]
    pub end_time: bool,
    /// With `timestamps`: milliseconds.
    #[serde(rename = "millisecondes")]
    pub milliseconds: bool,
    /// Subtitles (srt, vtt): cut at this many characters per line, 0 for no cut.
    #[serde(rename = "caracteresParLigne")]
    pub chars_per_line: usize,
    /// With a cut: several lines per subtitle. False: one subtitle per line,
    /// the time of the segment shared in proportion to the characters.
    #[serde(rename = "lignesMultiples")]
    pub multiple_lines: bool,
    /// Line of the custom format, with the fields of `TEMPLATE_FIELDS`
    /// between braces; `\n` and `\t` break the line and tabulate.
    #[serde(rename = "modele")]
    pub template: String,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            timestamps: false,
            end_time: false,
            milliseconds: false,
            chars_per_line: 0,
            multiple_lines: true,
            template: DEFAULT_TEMPLATE.to_string(),
        }
    }
}

/// Lenient reading: a missing or null key takes its default, values are
/// brought back within bounds.
#[derive(Deserialize)]
struct RawOptions {
    horodatage: Option<bool>,
    #[serde(rename = "heureDeFin")]
    heure_de_fin: Option<bool>,
    millisecondes: Option<bool>,
    #[serde(rename = "caracteresParLigne")]
    caracteres_par_ligne: Option<i64>,
    #[serde(rename = "lignesMultiples")]
    lignes_multiples: Option<bool>,
    modele: Option<String>,
}

impl From<RawOptions> for ExportOptions {
    fn from(raw: RawOptions) -> Self {
        let default = ExportOptions::default();
        let chars = raw.caracteres_par_ligne.unwrap_or(0).max(0);
        Self {
            timestamps: raw.horodatage.unwrap_or(default.timestamps),
            end_time: raw.heure_de_fin.unwrap_or(default.end_time),
            milliseconds: raw.millisecondes.unwrap_or(default.milliseconds),
            chars_per_line: usize::try_from(chars)
                .unwrap_or(MAX_CHARS_PER_LINE)
                .min(MAX_CHARS_PER_LINE),
            multiple_lines: raw.lignes_multiples.unwrap_or(default.multiple_lines),
            template: raw
                .modele
                .filter(|m| !m.is_empty() && m.chars().count() <= MAX_TEMPLATE_LENGTH)
                .unwrap_or(default.template),
        }
    }
}

/// A subtitle block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitle {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

/// Inner blanks reduced to one space.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The whole file in the asked format. An empty segment is skipped and
/// inner blanks are reduced to one space. Every file ends with a line break.
pub fn text(segments: &[Segment], format: Format, options: &ExportOptions) -> String {
    let full: Vec<(&Segment, String)> = segments
        .iter()
        .map(|s| (s, squeeze(&s.text)))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    let document_lines = || -> Vec<String> {
        full.iter()
            .map(|(s, t)| {
                let mut stamp = short_timestamp(s.start, options.milliseconds);
                if options.end_time {
                    stamp += " - ";
                    stamp += &short_timestamp(s.start.max(s.end), options.milliseconds);
                }
                format!("[{stamp}] {t}")
            })
            .collect()
    };
    let body = || -> Vec<String> {
        if options.timestamps {
            document_lines()
        } else {
            full.iter().map(|(_, t)| t.clone()).collect()
        }
    };
    let ended = |lines: Vec<String>, separator: &str| {
        if lines.is_empty() {
            String::new()
        } else {
            lines.join(separator) + "\n"
        }
    };
    match format {
        // Without timestamps, one running text on a single line.
        Format::Txt => ended(body(), if options.timestamps { "\n" } else { " " }),
        Format::Md => ended(body().iter().map(|l| escape_markdown(l)).collect(), "\n\n"),
        Format::Html => {
            let paragraphs: Vec<String> = body()
                .iter()
                .map(|l| format!("<p>{}</p>", escape_html(l)))
                .collect();
            format!(
                "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Transcription</title></head><body>\n{}</body></html>\n",
                ended(paragraphs, "\n")
            )
        }
        Format::Csv => {
            let mut lines = vec!["debut,fin,texte".to_string()];
            lines.extend(full.iter().map(|(s, t)| {
                [
                    timestamp(s.start, "."),
                    timestamp(s.start.max(s.end), "."),
                    t.clone(),
                ]
                .map(|field| csv_field(&field))
                .join(",")
            }));
            lines.join("\n") + "\n"
        }
        Format::Srt => subtitles(&full, options)
            .iter()
            .enumerate()
            .map(|(i, b)| {
                format!(
                    "{}\n{} --> {}\n{}\n",
                    i + 1,
                    timestamp(b.start, ","),
                    timestamp(b.end, ","),
                    b.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Format::Vtt => {
            // WebVTT reserves & and < in the text of a cue.
            let mut blocks = vec!["WEBVTT\n".to_string()];
            blocks.extend(subtitles(&full, options).iter().map(|b| {
                let t = b.text.replace('&', "&amp;").replace('<', "&lt;");
                format!(
                    "{} --> {}\n{}\n",
                    timestamp(b.start, "."),
                    timestamp(b.end, "."),
                    t
                )
            }));
            blocks.join("\n")
        }
        Format::Custom => ended(
            full.iter()
                .enumerate()
                .map(|(i, (s, t))| fill_template(&options.template, i + 1, s, t, options))
                .collect(),
            "\n",
        ),
        Format::Json => {
            let bare: Vec<DetailedSegment> = segments
                .iter()
                .map(|s| DetailedSegment {
                    segment: s.clone(),
                    words: Vec::new(),
                })
                .collect();
            json(&bare)
        }
    }
}

/// What copy and export from the screen write: every segment with a speaker
/// starts with the name ("Claire : ...").
pub fn with_speakers(segments: &[Segment]) -> Vec<Segment> {
    segments
        .iter()
        .map(|s| match &s.speaker {
            Some(name) => s.with_text(format!("{name} : {}", s.text)),
            None => s.clone(),
        })
        .collect()
}

/// One line of the custom format. An unknown field stays as written, braces
/// included: the mistake shows in the file. `\n` and `\t` are the only
/// escaped sequences.
pub fn fill_template(
    template: &str,
    rank: usize,
    segment: &Segment,
    text: &str,
    options: &ExportOptions,
) -> String {
    let start = segment.start.max(0);
    let end = segment.end.max(start);
    let value = |name: &str| -> Option<String> {
        Some(match name {
            "numero" => rank.to_string(),
            "debut" => short_timestamp(start, options.milliseconds),
            "fin" => short_timestamp(end, options.milliseconds),
            "duree" => short_timestamp(end - start, options.milliseconds),
            "texte" => text.to_string(),
            "personne" => segment.speaker.clone().unwrap_or_default(),
            _ => return None,
        })
    };
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let name = &rest[open + 1..open + close];
        match value(name) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out.replace("\\n", "\n").replace("\\t", "\t")
}

/// Subtitles from the options: without a cut, one per segment; with a cut,
/// lines of `chars_per_line` at most, joined or spread over the time.
pub fn subtitles(full: &[(&Segment, String)], options: &ExportOptions) -> Vec<Subtitle> {
    let mut out = Vec::new();
    for (segment, text) in full {
        let (start, end) = (segment.start, segment.start.max(segment.end));
        let lines = match options.chars_per_line {
            0 => vec![text.clone()],
            width => cut(text, width),
        };
        if options.chars_per_line == 0 || options.multiple_lines || lines.len() == 1 {
            out.push(Subtitle {
                start,
                end,
                text: lines.join("\n"),
            });
            continue;
        }
        let total: i64 = lines.iter().map(|l| l.chars().count() as i64).sum();
        let (mut from, mut done) = (start, 0);
        for line in lines {
            done += line.chars().count() as i64;
            let to = if done == total {
                end
            } else {
                start + (end - start) * done / total
            };
            out.push(Subtitle {
                start: from,
                end: to,
                text: line,
            });
            from = to;
        }
    }
    out
}

/// Greedy cut by words; a word longer than `width` stays whole.
pub fn cut(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut length = 0;
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let word_length = word.chars().count();
        if current.is_empty() {
            current.push_str(word);
            length = word_length;
        } else if length + 1 + word_length <= width {
            current.push(' ');
            current.push_str(word);
            length += 1 + word_length;
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
            length = word_length;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// "hh:mm:ss" + separator + "mmm"; hours go past 99 if needed.
pub fn timestamp(ms: i64, separator: &str) -> String {
    let ms = ms.max(0);
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// "0:01:05", or "0:01:05.250" with the milliseconds.
pub fn short_timestamp(ms: i64, milliseconds: bool) -> String {
    let ms = ms.max(0);
    let stamp = format!(
        "{}:{:02}:{:02}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60
    );
    if milliseconds {
        format!("{stamp}.{:03}", ms % 1000)
    } else {
        stamp
    }
}

fn csv_field(field: &str) -> String {
    if field.contains(|c: char| c == ',' || c == '"' || is_newline(c)) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A dictated text that starts with "#" or "-" must not become a heading
/// or a list.
fn escape_markdown(text: &str) -> String {
    match text.chars().next() {
        Some(c) if "#->*+".contains(c) || (c.is_numeric() && text.contains(". ")) => {
            format!("\\{text}")
        }
        _ => text.to_string(),
    }
}

/// json: `{"segments":[{"debut":0,"fin":1250,"mots":[...],"texte":"..."}]}`,
/// times in ms, sorted keys, indented. `mots` is empty when the source has
/// no words.
pub fn json(detailed: &[DetailedSegment]) -> String {
    // Fields are declared in key order: the output is sorted without relying
    // on how serde_json orders a map.
    #[derive(Serialize)]
    struct OutWord<'a> {
        debut: i64,
        fin: i64,
        texte: &'a str,
    }
    #[derive(Serialize)]
    struct OutSegment<'a> {
        debut: i64,
        fin: i64,
        mots: Vec<OutWord<'a>>,
        texte: String,
    }
    #[derive(Serialize)]
    struct Root<'a> {
        segments: Vec<OutSegment<'a>>,
    }
    let root = Root {
        segments: detailed
            .iter()
            .filter_map(|d| {
                let texte = squeeze(&d.segment.text);
                (!texte.is_empty()).then(|| OutSegment {
                    debut: d.segment.start.max(0),
                    fin: d.segment.start.max(d.segment.end),
                    mots: d
                        .words
                        .iter()
                        .map(|w| OutWord {
                            debut: w.start,
                            fin: w.end,
                            texte: &w.text,
                        })
                        .collect(),
                    texte,
                })
            })
            .collect(),
    };
    let mut out =
        serde_json::to_string_pretty(&root).expect("strings and integers always serialize to JSON");
    out.push('\n');
    out
}

// MARK: Markdown report of a meeting

const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// "21 novembre 2026 à 10:02", in the given time zone.
pub fn french_long_date<Tz: TimeZone>(date: DateTime<Utc>, zone: &Tz) -> String {
    let local = date.with_timezone(zone);
    format!(
        "{} {} {} à {}:{:02}",
        local.day(),
        MONTHS[local.month0() as usize],
        local.year(),
        local.hour(),
        local.minute()
    )
}

/// Abbreviated French duration, at least one second: "45 min",
/// "1 h, 2 min et 5 s". As on the Mac, a narrow no-break space comes before
/// "h" and "s", a no-break space before "min".
pub fn french_duration(seconds: f64) -> String {
    // A NaN gives one second, an infinite value saturates.
    let total = seconds.round().max(1.0) as u64;
    let parts: Vec<String> = [
        (total / 3600, "\u{202F}h"),
        (total / 60 % 60, "\u{00A0}min"),
        (total % 60, "\u{202F}s"),
    ]
    .iter()
    .filter(|(value, _)| *value > 0)
    .map(|(value, unit)| format!("{value}{unit}"))
    .collect();
    match &parts[..] {
        [all @ .., last] if !all.is_empty() => format!("{} et {last}", all.join(", ")),
        _ => parts.concat(),
    }
}

/// A title made safe as a file name: "/" and ":" become "-" as on the Mac,
/// and so do the other characters Windows refuses in a name.
// ponytail: reserved device names (CON, NUL...) are not handled; prefix
// them if a title ever is one.
pub fn safe_file_name(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            '/' | ':' | '\\' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect()
}

/// The report of a meeting in Markdown: header, report, notes, transcription.
/// The transcription is `project.segments` as they are: the "Moi : " and
/// "Autres : " prefixes show, the speaker names do not (pass a project whose
/// segments went through `with_speakers` to have them).
pub fn meeting_markdown<Tz: TimeZone>(
    project: &Project,
    title: &str,
    info: &MeetingInfo,
    zone: &Tz,
) -> String {
    let mut lines = vec![
        format!("# {title}"),
        String::new(),
        format!("- Date : {}", french_long_date(info.start, zone)),
    ];
    if let Some(duration) = project.audio_duration {
        lines.push(format!("- Durée : {}", french_duration(duration)));
    }
    if let Some(app) = &info.app {
        lines.push(format!("- App : {app}"));
    }
    if !info.guests.is_empty() {
        lines.push(format!("- Invités : {}", info.guests.join(", ")));
    }
    if let Some(summary) = &project.summary {
        lines.extend([
            String::new(),
            "## Compte rendu".into(),
            String::new(),
            summary.clone(),
        ]);
    }
    if let Some(notes) = &project.notes {
        lines.extend([String::new(), "## Notes".into(), String::new()]);
        lines.extend(
            notes
                .split('\n')
                .filter(|n| !n.is_empty())
                .map(|n| format!("- {n}")),
        );
    }
    let transcription = text(&project.segments, Format::Md, &ExportOptions::default());
    let transcription = transcription.trim_matches(is_newline);
    if !transcription.is_empty() {
        lines.extend([
            String::new(),
            "## Transcription".into(),
            String::new(),
            transcription.into(),
        ]);
    }
    lines.join("\n") + "\n"
}

/// "2026-11-21 Point produit.md": the date first, for the order of the
/// folder, in the given time zone.
pub fn markdown_file_name<Tz: TimeZone>(title: &str, start: DateTime<Utc>, zone: &Tz) -> String {
    let local = start.with_timezone(zone);
    let clean = safe_file_name(title);
    let clean = clean.trim_matches(crate::text::is_space);
    format!(
        "{:04}-{:02}-{:02} {}.md",
        local.year(),
        local.month(),
        local.day(),
        if clean.is_empty() { "Réunion" } else { clean }
    )
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("Écriture impossible : {path} : {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Aucun nom libre pour {0} : 999 fichiers portent déjà ce nom.")]
    NoFreeName(PathBuf),
}

/// Writes the Markdown report in `dir` without ever replacing a file of the
/// folder. Returns the file written.
pub fn write_meeting_markdown<Tz: TimeZone>(
    project: &Project,
    title: &str,
    info: &MeetingInfo,
    dir: &Path,
    zone: &Tz,
) -> Result<PathBuf, ExportError> {
    fs::create_dir_all(dir).map_err(|source| ExportError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    write_new(
        &dir.join(markdown_file_name(title, info.start, zone)),
        meeting_markdown(project, title, info, zone).as_bytes(),
    )
}

/// Writes to `path`, or to "name-2.ext", "name-3.ext"... up to 999 when the
/// name is taken: an output already there, maybe edited by hand, is never
/// replaced. Returns the file written.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<PathBuf, ExportError> {
    let io_error = |path: &Path, source| ExportError::Io {
        path: path.to_path_buf(),
        source,
    };
    for i in 1..=999 {
        let candidate = if i == 1 {
            path.to_path_buf()
        } else {
            numbered(path, i)
        };
        // `create_new` fails when the name is taken: no race between the
        // check and the write, and it works where hard links do not (exFAT).
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io_error(&candidate, e)),
        };
        if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            drop(file);
            // The write error is the one reported; the half-written file is
            // ours and must not stay under the final name.
            let _ = fs::remove_file(&candidate);
            return Err(io_error(&candidate, e));
        }
        return Ok(candidate);
    }
    Err(ExportError::NoFreeName(path.to_path_buf()))
}

fn numbered(path: &Path, i: u32) -> PathBuf {
    let mut name = path.file_stem().map(OsString::from).unwrap_or_default();
    name.push(format!("-{i}"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn sample() -> Vec<Segment> {
        vec![
            Segment::new("Bonjour à tous, voici le point.", 1250, 3900),
            Segment::new("# Fish & <chips>", 61_000, 62_500),
        ]
    }

    fn defaults() -> ExportOptions {
        ExportOptions::default()
    }

    /// Paris in November: UTC+1.
    fn paris() -> FixedOffset {
        FixedOffset::east_opt(3600).unwrap()
    }

    fn at(day: u32, hour: u32) -> DateTime<Utc> {
        paris()
            .with_ymd_and_hms(2026, 11, day, hour, 0, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn text_formats() {
        let s = sample();
        assert_eq!(
            text(&s, Format::Txt, &defaults()),
            "Bonjour à tous, voici le point. # Fish & <chips>\n"
        );
        assert_eq!(
            text(&s, Format::Md, &defaults()),
            "Bonjour à tous, voici le point.\n\n\\# Fish & <chips>\n"
        );
        assert_eq!(
            text(&s, Format::Html, &defaults()),
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Transcription</title></head><body>\n<p>Bonjour à tous, voici le point.</p>\n<p># Fish &amp; &lt;chips&gt;</p>\n</body></html>\n"
        );
        assert_eq!(
            text(&s, Format::Csv, &defaults()),
            "debut,fin,texte\n00:00:01.250,00:00:03.900,\"Bonjour à tous, voici le point.\"\n00:01:01.000,00:01:02.500,# Fish & <chips>\n"
        );
        assert_eq!(
            text(&s, Format::Srt, &defaults()),
            "1\n00:00:01,250 --> 00:00:03,900\nBonjour à tous, voici le point.\n\n2\n00:01:01,000 --> 00:01:02,500\n# Fish & <chips>\n"
        );
        assert_eq!(
            text(&s, Format::Vtt, &defaults()),
            "WEBVTT\n\n00:00:01.250 --> 00:00:03.900\nBonjour à tous, voici le point.\n\n00:01:01.000 --> 00:01:02.500\n# Fish &amp; &lt;chips>\n"
        );
        assert_eq!(
            text(&s, Format::Custom, &defaults()),
            "[0:00:01] Bonjour à tous, voici le point.\n[0:01:01] # Fish & <chips>\n"
        );
    }

    #[test]
    fn empty_segments_and_blanks() {
        let s = [
            Segment::new("  ", 0, 10),
            Segment::new(" Bonjour \n à  tous ", 10, 20),
            Segment::new("", 20, 30),
        ];
        assert_eq!(text(&s, Format::Txt, &defaults()), "Bonjour à tous\n");
        for format in [Format::Txt, Format::Md, Format::Srt, Format::Custom] {
            assert_eq!(text(&s[..1], format, &defaults()), "", "{format:?}");
        }
        assert_eq!(text(&[], Format::Vtt, &defaults()), "WEBVTT\n");
        assert_eq!(text(&[], Format::Csv, &defaults()), "debut,fin,texte\n");
        assert_eq!(
            text(&[], Format::Html, &defaults()),
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Transcription</title></head><body>\n</body></html>\n"
        );
        assert_eq!(
            text(&[], Format::Json, &defaults()),
            "{\n  \"segments\": []\n}\n"
        );
        assert_eq!(
            text(
                &[Segment::new("2. Suite", 0, 1), Segment::new("2 fois", 1, 2)],
                Format::Md,
                &defaults()
            ),
            "\\2. Suite\n\n2 fois\n"
        );
    }

    #[test]
    fn options() {
        let s = sample();
        let mut o = ExportOptions {
            timestamps: true,
            end_time: true,
            ..defaults()
        };
        assert_eq!(
            text(&s, Format::Txt, &o),
            "[0:00:01 - 0:00:03] Bonjour à tous, voici le point.\n[0:01:01 - 0:01:02] # Fish & <chips>\n"
        );
        o.milliseconds = true;
        o.end_time = false;
        assert_eq!(
            text(&s[..1], Format::Md, &o),
            "[0:00:01.250] Bonjour à tous, voici le point.\n"
        );

        let mut o = ExportOptions {
            chars_per_line: 16,
            ..defaults()
        };
        assert_eq!(
            text(&s[..1], Format::Srt, &o),
            "1\n00:00:01,250 --> 00:00:03,900\nBonjour à tous,\nvoici le point.\n"
        );
        o.multiple_lines = false;
        assert_eq!(
            text(&s[..1], Format::Srt, &o),
            "1\n00:00:01,250 --> 00:00:02,575\nBonjour à tous,\n\n2\n00:00:02,575 --> 00:00:03,900\nvoici le point.\n"
        );
        assert_eq!(
            cut("anticonstitutionnellement oui", 5),
            ["anticonstitutionnellement", "oui"]
        );

        let read: ExportOptions =
            serde_json::from_str(r#"{"caracteresParLigne":999,"ips":7}"#).unwrap();
        assert_eq!(
            read,
            ExportOptions {
                chars_per_line: 200,
                ..defaults()
            }
        );
        let read: ExportOptions =
            serde_json::from_str(r#"{"caracteresParLigne":-3,"modele":"","horodatage":true}"#)
                .unwrap();
        assert_eq!(
            read,
            ExportOptions {
                timestamps: true,
                ..defaults()
            }
        );
        let custom = ExportOptions {
            template: "{texte}".into(),
            chars_per_line: 42,
            ..defaults()
        };
        let written = serde_json::to_string(&custom).unwrap();
        assert_eq!(
            written,
            r#"{"horodatage":false,"heureDeFin":false,"millisecondes":false,"caracteresParLigne":42,"lignesMultiples":true,"modele":"{texte}"}"#
        );
        assert_eq!(
            serde_json::from_str::<ExportOptions>(&written).unwrap(),
            custom
        );
        assert_eq!(serde_json::to_string(&Format::Custom).unwrap(), "\"perso\"");
        assert_eq!(
            serde_json::from_str::<Format>("\"srt\"").unwrap(),
            Format::Srt
        );
        assert_eq!(Format::Custom.extension(), "txt");
    }

    #[test]
    fn custom_template() {
        let s = Segment {
            speaker: Some("Claire".into()),
            ..Segment::new("Bonjour", 1250, 3900)
        };
        let o = ExportOptions {
            milliseconds: true,
            ..defaults()
        };
        assert_eq!(
            fill_template(
                "{numero}\\t{debut} {fin} {duree} {personne} : {texte}\\n{inconnu} {ouvert",
                3,
                &s,
                "Bonjour",
                &o
            ),
            "3\t0:00:01.250 0:00:03.900 0:00:02.650 Claire : Bonjour\n{inconnu} {ouvert"
        );
        let named = with_speakers(&[s.clone(), Segment::new("Moi : Salut", 4000, 4500)]);
        assert_eq!(
            text(&named, Format::Txt, &defaults()),
            "Claire : Bonjour Moi : Salut\n"
        );
        assert_eq!(named[0].speaker, s.speaker);
    }

    #[test]
    fn json_export() {
        let s = sample();
        let detailed = vec![
            DetailedSegment {
                segment: Segment::new("Bonjour  à tous", -5, 900),
                words: vec![crate::library::Word {
                    text: "Bonjour".into(),
                    start: 0,
                    end: 400,
                }],
            },
            DetailedSegment {
                segment: Segment::new(" ", 900, 1000),
                words: vec![],
            },
        ];
        assert_eq!(
            json(&detailed),
            "{\n  \"segments\": [\n    {\n      \"debut\": 0,\n      \"fin\": 900,\n      \"mots\": [\n        {\n          \"debut\": 0,\n          \"fin\": 400,\n          \"texte\": \"Bonjour\"\n        }\n      ],\n      \"texte\": \"Bonjour à tous\"\n    }\n  ]\n}\n"
        );
        let plain: serde_json::Value =
            serde_json::from_str(&text(&s, Format::Json, &defaults())).unwrap();
        assert_eq!(plain["segments"][1]["texte"], "# Fish & <chips>");
        assert_eq!(plain["segments"][1]["mots"], serde_json::json!([]));
        assert_eq!(plain["segments"][0]["debut"], 1250);
    }

    #[test]
    fn dates_and_durations_in_french() {
        assert_eq!(
            french_long_date(at(21, 10) + chrono::Duration::minutes(2), &paris()),
            "21 novembre 2026 à 10:02"
        );
        assert_eq!(
            french_long_date(at(1, 1), &paris()),
            "1 novembre 2026 à 1:00"
        );
        assert_eq!(
            french_long_date(at(21, 10), &Utc),
            "21 novembre 2026 à 9:00"
        );
        for (seconds, expected) in [
            (0.2, "1\u{202F}s"),
            (45.0, "45\u{202F}s"),
            (59.5, "1\u{00A0}min"),
            (61.0, "1\u{00A0}min et 1\u{202F}s"),
            (2700.0, "45\u{00A0}min"),
            (2843.5, "47\u{00A0}min et 24\u{202F}s"),
            (3600.0, "1\u{202F}h"),
            (3605.0, "1\u{202F}h et 5\u{202F}s"),
            (3725.4, "1\u{202F}h, 2\u{00A0}min et 5\u{202F}s"),
            (90061.0, "25\u{202F}h, 1\u{00A0}min et 1\u{202F}s"),
            (f64::NAN, "1\u{202F}s"),
        ] {
            assert_eq!(french_duration(seconds), expected, "{seconds}");
        }
    }

    fn meeting() -> (Project, MeetingInfo) {
        let mut info = MeetingInfo::new(at(21, 14));
        info.app = Some("zoom.us".into());
        info.guests = vec!["Léa Martin".into(), "Hugo".into()];
        let mut project = Project::new("Point produit", "fr", at(21, 14));
        project.segments = vec![Segment::new("Bonjour à tous", 0, 900)];
        project.summary = Some("Décisions\n• Budget validé".into());
        project.notes = Some("0:12  Budget à revoir".into());
        project.audio_duration = Some(2700.0);
        project.meeting = Some(info.clone());
        (project, info)
    }

    #[test]
    fn markdown_report() {
        let (project, info) = meeting();
        let md = meeting_markdown(&project, "Point produit", &info, &paris());
        assert_eq!(
            md,
            "# Point produit\n\n- Date : 21 novembre 2026 à 14:00\n- Durée : 45\u{00A0}min\n- App : zoom.us\n- Invités : Léa Martin, Hugo\n\n## Compte rendu\n\nDécisions\n• Budget validé\n\n## Notes\n\n- 0:12  Budget à revoir\n\n## Transcription\n\nBonjour à tous\n"
        );
        let bare = Project::new("x", "fr", at(21, 14));
        assert_eq!(
            meeting_markdown(&bare, "Sans rien", &MeetingInfo::new(at(21, 14)), &paris()),
            "# Sans rien\n\n- Date : 21 novembre 2026 à 14:00\n"
        );
        assert_eq!(
            markdown_file_name("Budget 2027 : point / arbitrage", at(21, 14), &paris()),
            "2026-11-21 Budget 2027 - point - arbitrage.md"
        );
        assert_eq!(
            markdown_file_name("  ", at(21, 14), &paris()),
            "2026-11-21 Réunion.md"
        );
        // Local day, not the UTC one; characters Windows refuses are replaced.
        assert_eq!(
            markdown_file_name("Ça va ?", at(22, 0), &paris()),
            "2026-11-22 Ça va -.md"
        );
        assert_eq!(safe_file_name("Point: équipe/lundi"), "Point- équipe-lundi");
    }

    #[test]
    fn never_replaces_a_file() {
        let (project, info) = meeting();
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("markdown");
        let one =
            write_meeting_markdown(&project, "Point produit", &info, &here, &paris()).unwrap();
        let two =
            write_meeting_markdown(&project, "Point produit", &info, &here, &paris()).unwrap();
        assert_eq!(one.file_name().unwrap(), "2026-11-21 Point produit.md");
        assert_eq!(two.file_name().unwrap(), "2026-11-21 Point produit-2.md");
        assert_eq!(
            fs::read_to_string(&one).unwrap(),
            meeting_markdown(&project, "Point produit", &info, &paris())
        );

        let target = dir.path().join("Point- équipe-lundi.txt");
        assert_eq!(write_new(&target, b"a").unwrap(), target);
        assert_eq!(
            write_new(&target, b"b").unwrap().file_name().unwrap(),
            "Point- équipe-lundi-2.txt"
        );
        assert_eq!(
            write_new(&target, b"c").unwrap().file_name().unwrap(),
            "Point- équipe-lundi-3.txt"
        );
        assert_eq!(fs::read(&target).unwrap(), b"a");
        let bare = dir.path().join("notes");
        write_new(&bare, b"a").unwrap();
        assert_eq!(
            write_new(&bare, b"b").unwrap().file_name().unwrap(),
            "notes-2"
        );
        let missing = dir.path().join("absent").join("x.txt");
        assert!(matches!(
            write_new(&missing, b"a"),
            Err(ExportError::Io { .. })
        ));
    }
}
