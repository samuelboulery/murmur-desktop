//! The library: one JSON file per kept transcription or meeting, in the
//! exact format the macOS app writes (French keys, ISO 8601 UTC dates
//! without fractional seconds, uppercase UUIDs, absent optionals).

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::text::{fold, natural_cmp, trim_spaces};

/// Timed text. `start` and `end` are milliseconds from the start of the
/// track's audio file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    #[serde(rename = "texte")]
    pub text: String,
    #[serde(rename = "debut")]
    pub start: i64,
    #[serde(rename = "fin")]
    pub end: i64,
    /// Required on read, as in the Swift decoder.
    #[serde(rename = "favori")]
    pub favorite: bool,
    /// Who speaks; absent from the file when `None`.
    #[serde(rename = "personne", default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

impl Segment {
    pub fn new(text: impl Into<String>, start: i64, end: i64) -> Self {
        Self {
            text: text.into(),
            start,
            end,
            favorite: false,
            speaker: None,
        }
    }

    /// Copy with another text: favorite and speaker follow the segment.
    pub fn with_text(&self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..self.clone()
        }
    }
}

/// A timed word of the original transcription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    #[serde(rename = "texte")]
    pub text: String,
    #[serde(rename = "debut")]
    pub start: i64,
    #[serde(rename = "fin")]
    pub end: i64,
}

/// A segment as first transcribed, with its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailedSegment {
    pub segment: Segment,
    #[serde(rename = "mots")]
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTranslation {
    #[serde(rename = "langue")]
    pub language: String,
    pub segments: Vec<Segment>,
}

/// A thing to do, taken from the "Actions" part of the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    #[serde(rename = "texte")]
    pub text: String,
    /// Required on read, as in the Swift decoder.
    #[serde(rename = "faite")]
    pub done: bool,
    /// Identifier of the reminder made for this action on the Mac.
    #[serde(rename = "rappel", default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<String>,
}

impl Action {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            done: false,
            reminder: None,
        }
    }
}

/// What a meeting carries on top of a transcribed file. Read leniently:
/// only `debut` is required, as in the Swift decoder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingInfo {
    #[serde(rename = "debut", with = "iso_date")]
    pub start: DateTime<Utc>,
    /// Displayed name of the recorded app; `None` for the whole system sound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(rename = "invites", default, deserialize_with = "null_as_default")]
    pub guests: Vec<String>,
    /// Raw value of the template of the last report (`summary::Template`).
    #[serde(
        rename = "gabarit",
        default = "default_template",
        deserialize_with = "template_or_default"
    )]
    pub template: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub actions: Vec<Action>,
}

impl MeetingInfo {
    pub fn new(start: DateTime<Utc>) -> Self {
        Self {
            start,
            app: None,
            guests: Vec::new(),
            template: default_template(),
            actions: Vec::new(),
        }
    }
}

pub(crate) fn default_template() -> String {
    "decisions".to_string()
}

pub(crate) fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

pub(crate) fn template_or_default<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_else(default_template))
}

/// Dates as `JSONEncoder.dateEncodingStrategy = .iso8601` writes them:
/// "2026-11-21T09:02:00Z". Fractional seconds and offsets are accepted on read.
pub(crate) mod iso_date {
    use super::*;

    pub fn serialize<S: Serializer>(date: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&date.to_rfc3339_opts(SecondsFormat::Secs, true))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
        let text = String::deserialize(d)?;
        DateTime::parse_from_rfc3339(&text)
            .map(|date| date.with_timezone(&Utc))
            .map_err(serde::de::Error::custom)
    }
}

/// Foundation writes a UUID in uppercase; any case reads back.
fn upper_uuid<S: Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(id.as_hyphenated().encode_upper(&mut Uuid::encode_buffer()))
}

/// A kept transcription (`ProjetFichier`); a meeting when `meeting` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(serialize_with = "upper_uuid")]
    pub id: Uuid,
    /// Displayed title, renamable.
    #[serde(rename = "titre")]
    pub title: String,
    /// Name given at the start: the typed title or the file name.
    #[serde(rename = "nom")]
    pub name: String,
    /// Path of the transcribed media; for a meeting, its first track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(rename = "langue")]
    pub language: String,
    #[serde(rename = "cree", with = "iso_date")]
    pub created: DateTime<Utc>,
    #[serde(rename = "modifie", with = "iso_date")]
    pub modified: DateTime<Utc>,
    /// Segments as transcribed, with their words.
    #[serde(rename = "detailles")]
    pub detailed: Vec<DetailedSegment>,
    /// Segments as edited, favorites included.
    pub segments: Vec<Segment>,
    #[serde(
        rename = "traduction",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub translation: Option<SavedTranslation>,
    /// The report.
    #[serde(rename = "resume", default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Notebook notes, one per line (`notes` module).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(rename = "reunion", default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<MeetingInfo>,
    #[serde(
        rename = "etiquettes",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tags: Option<Vec<String>>,
    /// Length of the longest track, in seconds.
    #[serde(rename = "dureeSon", default, skip_serializing_if = "Option::is_none")]
    pub audio_duration: Option<f64>,
    /// Time the transcription took, in seconds.
    #[serde(
        rename = "dureeTraitement",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub processing_duration: Option<f64>,
}

impl Project {
    /// An empty project with a fresh identifier; `name` is also its title.
    pub fn new(name: impl Into<String>, language: impl Into<String>, now: DateTime<Utc>) -> Self {
        let name = name.into();
        Self {
            id: Uuid::new_v4(),
            title: name.clone(),
            name,
            source: None,
            language: language.into(),
            created: now,
            modified: now,
            detailed: Vec::new(),
            segments: Vec::new(),
            translation: None,
            summary: None,
            notes: None,
            meeting: None,
            tags: None,
            audio_duration: None,
            processing_duration: None,
        }
    }

    /// Number of favorite segments.
    pub fn favorites(&self) -> usize {
        self.segments.iter().filter(|s| s.favorite).count()
    }
}

/// A `.json` file of the library folder that could not be read. It is left
/// in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableFile {
    pub name: String,
    pub error: String,
}

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("Bibliothèque illisible : {0}")]
    ReadDir(#[source] io::Error),
    #[error("Transcription non gardée dans la bibliothèque : {0}")]
    Write(#[source] io::Error),
    #[error("Transcription non gardée dans la bibliothèque : {0}")]
    Encode(#[source] serde_json::Error),
    #[error("Transcription non retirée : {0}")]
    Delete(#[source] io::Error),
    #[error("Transcription introuvable : {0}")]
    NotFound(Uuid),
}

/// Order of `Library::filter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Modified,
    Created,
    Title,
}

/// Subfolder of the library where `Library::delete` moves files.
pub const TRASH_DIR: &str = "corbeille";

/// Without surrounding blanks, empty entries, or duplicates up to case and
/// accents: the first spelling stays.
pub fn normalize_tags<I, S>(tags: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for tag in tags {
        let tag = tag.as_ref().trim();
        let folded = fold(tag);
        if !tag.is_empty() && !seen.contains(&folded) {
            seen.push(folded);
            out.push(tag.to_string());
        }
    }
    out
}

/// The projects of a folder, all in memory.
// ponytail: everything is loaded at open; a separate index if a library
// grows past what fits comfortably in memory.
#[derive(Debug)]
pub struct Library {
    dir: PathBuf,
    projects: Vec<Project>,
    unreadable: Vec<UnreadableFile>,
    /// Searched text of each project, folded once and not on every keystroke.
    folded: HashMap<Uuid, String>,
}

impl Library {
    /// Reads every `*.json` of `dir`. A missing folder is an empty library;
    /// it is created by the first `save`.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, LibraryError> {
        let mut library = Self {
            dir: dir.into(),
            projects: Vec::new(),
            unreadable: Vec::new(),
            folded: HashMap::new(),
        };
        library.reload()?;
        Ok(library)
    }

    /// Reads the folder again. An unreadable file stays in place and is
    /// listed by `unreadable`; the others load, most recently modified first.
    pub fn reload(&mut self) -> Result<(), LibraryError> {
        self.projects.clear();
        self.unreadable.clear();
        self.folded.clear();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(LibraryError::ReadDir(e)),
        };
        for entry in entries {
            let path = entry.map_err(LibraryError::ReadDir)?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match read_project(&path) {
                Ok(project) => self.projects.push(project),
                Err(error) => self.unreadable.push(UnreadableFile {
                    name: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    error,
                }),
            }
        }
        self.projects.sort_by_key(|p| std::cmp::Reverse(p.modified));
        self.unreadable.sort_by(|a, b| a.name.cmp(&b.name));
        self.folded = self
            .projects
            .iter()
            .map(|p| (p.id, folded_text(p)))
            .collect();
        Ok(())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Projects in memory: by modification date after a load, and the last
    /// one written first.
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    pub fn unreadable(&self) -> &[UnreadableFile] {
        &self.unreadable
    }

    pub fn get(&self, id: Uuid) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// Path of a project's file: its uppercase UUID, as on the Mac.
    pub fn file(&self, id: Uuid) -> PathBuf {
        let mut buffer = Uuid::encode_buffer();
        let name = id.as_hyphenated().encode_upper(&mut buffer);
        self.dir.join(format!("{name}.json"))
    }

    /// Keeps the state sent by the editing screen. The title, tags and
    /// creation date already kept win: a rename or a tag set from the
    /// library survives later edits. `modified` is the caller's to set.
    pub fn save(&mut self, mut project: Project) -> Result<(), LibraryError> {
        if let Some(kept) = self.get(project.id) {
            project.title = kept.title.clone();
            project.tags = kept.tags.clone();
            project.created = kept.created;
        }
        self.write(project)
    }

    /// Renames a project. `Ok(false)` when there is nothing to do: unknown
    /// identifier, empty title, same title.
    pub fn rename(&mut self, id: Uuid, title: &str) -> Result<bool, LibraryError> {
        let title = title.trim();
        let Some(mut project) = self.get(id).cloned() else {
            return Ok(false);
        };
        if title.is_empty() || project.title == title {
            return Ok(false);
        }
        project.title = title.to_string();
        self.write(project).map(|()| true)
    }

    /// Tags in use across the library, in alphabetical order.
    pub fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for tag in self.projects.iter().flat_map(|p| p.tags.iter().flatten()) {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        tags.sort_by(|a, b| natural_cmp(a, b));
        tags
    }

    /// True while a project still carries this exact tag.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.projects.iter().any(|p| carries(p, tag))
    }

    /// Replaces the tags of a project. A tag already in use elsewhere keeps
    /// its spelling: "BUDGET" joins "Budget". `Ok(false)` when nothing changes.
    pub fn set_tags<S: AsRef<str>>(&mut self, id: Uuid, tags: &[S]) -> Result<bool, LibraryError> {
        let in_use = self.tags();
        let cleaned = normalize_tags(tags.iter().map(|tag| {
            let folded = fold(tag.as_ref().trim());
            in_use
                .iter()
                .find(|used| fold(used) == folded)
                .map_or(tag.as_ref(), String::as_str)
        }));
        let Some(mut project) = self.get(id).cloned() else {
            return Ok(false);
        };
        if project.tags.as_deref().unwrap_or_default() == cleaned {
            return Ok(false);
        }
        project.tags = (!cleaned.is_empty()).then_some(cleaned);
        self.write(project).map(|()| true)
    }

    /// Adds tags to those the project already carries.
    pub fn add_tags<S: AsRef<str>>(&mut self, id: Uuid, new: &[S]) -> Result<bool, LibraryError> {
        let mut tags = self
            .get(id)
            .and_then(|p| p.tags.clone())
            .unwrap_or_default();
        tags.extend(new.iter().map(|t| t.as_ref().to_string()));
        self.set_tags(id, &tags)
    }

    /// Moves the project's file to the `corbeille` subfolder of the library:
    /// nothing is erased, and a file already there is never replaced. The
    /// audio is not touched. Returns where the file went.
    pub fn delete(&mut self, id: Uuid) -> Result<PathBuf, LibraryError> {
        if self.get(id).is_none() {
            return Err(LibraryError::NotFound(id));
        }
        let trash = self.dir.join(TRASH_DIR);
        fs::create_dir_all(&trash).map_err(LibraryError::Delete)?;
        let file = self.file(id);
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = (1..=999)
            .map(|i| match i {
                1 => trash.join(format!("{stem}.json")),
                i => trash.join(format!("{stem}-{i}.json")),
            })
            .find(|candidate| !candidate.exists())
            .ok_or_else(|| LibraryError::Delete(io::ErrorKind::AlreadyExists.into()))?;
        fs::rename(&file, &target).map_err(LibraryError::Delete)?;
        self.projects.retain(|p| p.id != id);
        self.folded.remove(&id);
        Ok(target)
    }

    /// Search without case or accents in the title, the name, the tags and
    /// the text of the segments (not the report, not the speakers). `tag`
    /// keeps the projects that carry it; a tag no project carries any more is
    /// ignored, so a stale filter does not empty the list.
    pub fn filter(
        &self,
        query: &str,
        favorites_only: bool,
        tag: Option<&str>,
        sort: Sort,
    ) -> Vec<&Project> {
        let needle = fold(trim_spaces(query));
        let tag = tag.filter(|t| self.has_tag(t));
        let mut kept: Vec<&Project> = self
            .projects
            .iter()
            .filter(|p| {
                (!favorites_only || p.favorites() > 0)
                    && tag.is_none_or(|t| carries(p, t))
                    && (needle.is_empty()
                        || self
                            .folded
                            .get(&p.id)
                            .is_some_and(|text| text.contains(&needle)))
            })
            .collect();
        match sort {
            Sort::Modified => kept.sort_by_key(|p| std::cmp::Reverse(p.modified)),
            Sort::Created => kept.sort_by_key(|p| std::cmp::Reverse(p.created)),
            Sort::Title => kept.sort_by(|a, b| natural_cmp(&a.title, &b.title)),
        }
        kept
    }

    fn write(&mut self, project: Project) -> Result<(), LibraryError> {
        fs::create_dir_all(&self.dir).map_err(LibraryError::Write)?;
        let bytes = serde_json::to_vec(&project).map_err(LibraryError::Encode)?;
        write_atomic(&self.file(project.id), &bytes).map_err(LibraryError::Write)?;
        self.projects.retain(|p| p.id != project.id);
        self.folded.insert(project.id, folded_text(&project));
        self.projects.insert(0, project);
        Ok(())
    }
}

fn carries(project: &Project, tag: &str) -> bool {
    project.tags.iter().flatten().any(|t| t == tag)
}

fn read_project(path: &Path) -> Result<Project, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn folded_text(project: &Project) -> String {
    let parts = [project.title.as_str(), project.name.as_str()]
        .into_iter()
        .chain(project.tags.iter().flatten().map(String::as_str))
        .chain(project.segments.iter().map(|s| s.text.as_str()));
    fold(&parts.collect::<Vec<_>>().join("\n"))
}

/// Writes through a temporary file of the same folder, then renames: a
/// reader never sees a half-written file. The temporary name does not end
/// in `.json`, so one left by a crash is not taken for a project.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path without a folder"))?;
    let tmp = dir.join(format!(".klythi-{}.tmp", Uuid::new_v4()));
    let written = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        // The write error is the one reported; a leftover temporary file is
        // harmless and has no `.json` extension.
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::Value;

    /// The example file of the specification (point 1.3), made-up values.
    const EXAMPLE: &str = r#"{"id":"0F3C2A10-1111-4222-8333-444455556666","titre":"Point produit","nom":"Point produit","source":"\/Users\/x\/Library\/Application Support\/klythi\/enregistrements\/2026-11-21_10-02-00\/autres\/2026-11-21_10-02-00.m4a",
 "langue":"fr","cree":"2026-11-21T09:50:11Z","modifie":"2026-11-21T09:55:40Z",
 "detailles":[{"segment":{"texte":"Bonjour","debut":1200,"fin":1900,"favori":false,"personne":"Intervenant 1"},"mots":[{"texte":"Bonjour","debut":1200,"fin":1900}]}],
 "segments":[{"texte":"Bonjour","debut":1200,"fin":1900,"favori":false,"personne":"Intervenant 1"},
             {"texte":"Moi : Salut","debut":2100,"fin":2600,"favori":true}],
 "resume":"En bref\n…\n\nActions\n• Qui : quoi","notes":"0:47  relancer le devis",
 "reunion":{"debut":"2026-11-21T09:02:00Z","app":"zoom.us","invites":["A","B"],"gabarit":"decisions",
            "actions":[{"texte":"Qui : quoi","faite":false}]},
 "etiquettes":["budget"],"dureeSon":2843.5,"dureeTraitement":212.3}"#;

    fn date(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, hour, 0, 0).unwrap()
    }

    fn project(title: &str, modified: DateTime<Utc>) -> Project {
        let mut p = Project::new(title, "fr", modified);
        p.segments = vec![Segment::new("Bonjour à tous", 0, 900)];
        p
    }

    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn example_file_round_trips() {
        let p: Project = serde_json::from_str(EXAMPLE).unwrap();
        assert_eq!(p.id.to_string(), "0f3c2a10-1111-4222-8333-444455556666");
        assert_eq!(p.title, "Point produit");
        assert_eq!(
            p.source.as_deref().unwrap(),
            "/Users/x/Library/Application Support/klythi/enregistrements/2026-11-21_10-02-00/autres/2026-11-21_10-02-00.m4a"
        );
        assert_eq!(
            p.created,
            Utc.with_ymd_and_hms(2026, 11, 21, 9, 50, 11).unwrap()
        );
        assert_eq!(
            p.detailed[0].words[0],
            Word {
                text: "Bonjour".into(),
                start: 1200,
                end: 1900
            }
        );
        assert_eq!(p.segments[0].speaker.as_deref(), Some("Intervenant 1"));
        assert!(p.segments[1].favorite && p.segments[1].speaker.is_none());
        assert_eq!(p.favorites(), 1);
        let meeting = p.meeting.as_ref().unwrap();
        assert_eq!(
            meeting.start,
            Utc.with_ymd_and_hms(2026, 11, 21, 9, 2, 0).unwrap()
        );
        assert_eq!(meeting.app.as_deref(), Some("zoom.us"));
        assert_eq!(meeting.guests, ["A", "B"]);
        assert_eq!(meeting.actions, [Action::new("Qui : quoi")]);
        assert_eq!(p.tags.as_deref().unwrap(), ["budget"]);
        assert_eq!(p.audio_duration, Some(2843.5));

        // Written back, the file says the same thing, key for key.
        let written = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Project>(&written).unwrap(), p);
        assert_eq!(
            serde_json::from_str::<Value>(&written).unwrap(),
            serde_json::from_str::<Value>(EXAMPLE).unwrap()
        );
    }

    #[test]
    fn written_file_has_exactly_the_swift_keys() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path().join("bibliotheque")).unwrap();
        let mut full: Project = serde_json::from_str(EXAMPLE).unwrap();
        full.translation = Some(SavedTranslation {
            language: "en".into(),
            segments: vec![Segment::new("Hello", 1200, 1900)],
        });
        full.meeting.as_mut().unwrap().actions[0].reminder = Some("r1".into());
        library.save(full.clone()).unwrap();

        let path = library.file(full.id);
        assert_eq!(
            path.file_name().unwrap().to_str().unwrap(),
            "0F3C2A10-1111-4222-8333-444455556666.json"
        );
        let text = fs::read_to_string(&path).unwrap();
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            keys(&json),
            [
                "cree",
                "detailles",
                "dureeSon",
                "dureeTraitement",
                "etiquettes",
                "id",
                "langue",
                "modifie",
                "nom",
                "notes",
                "resume",
                "reunion",
                "segments",
                "source",
                "titre",
                "traduction"
            ]
        );
        assert_eq!(json["id"], "0F3C2A10-1111-4222-8333-444455556666");
        assert_eq!(json["cree"], "2026-11-21T09:50:11Z");
        assert_eq!(keys(&json["detailles"][0]), ["mots", "segment"]);
        assert_eq!(
            keys(&json["detailles"][0]["mots"][0]),
            ["debut", "fin", "texte"]
        );
        assert_eq!(
            keys(&json["segments"][0]),
            ["debut", "favori", "fin", "personne", "texte"]
        );
        assert_eq!(
            keys(&json["segments"][1]),
            ["debut", "favori", "fin", "texte"]
        );
        assert_eq!(keys(&json["traduction"]), ["langue", "segments"]);
        assert_eq!(
            keys(&json["reunion"]),
            ["actions", "app", "debut", "gabarit", "invites"]
        );
        assert_eq!(
            keys(&json["reunion"]["actions"][0]),
            ["faite", "rappel", "texte"]
        );
        assert!(json["segments"][0]["debut"].is_i64());

        // Optionals at `None` are absent, never null.
        let bare = project("Fichier", date(21, 10));
        library.save(bare.clone()).unwrap();
        let json: Value =
            serde_json::from_str(&fs::read_to_string(library.file(bare.id)).unwrap()).unwrap();
        assert_eq!(
            keys(&json),
            [
                "cree",
                "detailles",
                "id",
                "langue",
                "modifie",
                "nom",
                "segments",
                "titre"
            ]
        );
        let mut meeting = MeetingInfo::new(date(21, 9));
        meeting.actions = vec![Action::new("a")];
        let json = serde_json::to_value(&meeting).unwrap();
        assert_eq!(keys(&json), ["actions", "debut", "gabarit", "invites"]);
        assert_eq!(keys(&json["actions"][0]), ["faite", "texte"]);
    }

    #[test]
    fn dates_are_written_without_fractions_and_read_with_them() {
        let with_fraction = EXAMPLE.replace("2026-11-21T09:55:40Z", "2026-11-21T09:55:40.123Z");
        let p: Project = serde_json::from_str(&with_fraction).unwrap();
        assert_eq!(p.modified.timestamp_subsec_millis(), 123);
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["modifie"], "2026-11-21T09:55:40Z");
        let with_offset = EXAMPLE.replace("2026-11-21T09:02:00Z", "2026-11-21T10:02:00+01:00");
        let p: Project = serde_json::from_str(&with_offset).unwrap();
        assert_eq!(
            p.meeting.unwrap().start,
            Utc.with_ymd_and_hms(2026, 11, 21, 9, 2, 0).unwrap()
        );
    }

    #[test]
    fn required_fields_are_required_as_in_swift() {
        let without_favorite = EXAMPLE.replace(r#","favori":true"#, "");
        assert!(serde_json::from_str::<Project>(&without_favorite).is_err());
        let without_done = EXAMPLE.replace(r#","faite":false"#, "");
        assert!(serde_json::from_str::<Project>(&without_done).is_err());
        assert!(serde_json::from_str::<MeetingInfo>(r#"{"app":"zoom.us"}"#).is_err());
        // A lowercase identifier and whole-number durations read back.
        let lower = EXAMPLE
            .replace("0F3C2A10", "0f3c2a10")
            .replace("2843.5", "2843");
        let p: Project = serde_json::from_str(&lower).unwrap();
        assert_eq!(p.audio_duration, Some(2843.0));
    }

    #[test]
    fn meeting_kept_before_a_key_existed_reads_back() {
        // Swift: "réunion gardée sans actions ni invités : relue, listes vides".
        let meeting: MeetingInfo =
            serde_json::from_str(r#"{"debut":"2026-11-18T11:06:40Z","app":"zoom.us"}"#).unwrap();
        let mut expected = MeetingInfo::new(Utc.with_ymd_and_hms(2026, 11, 18, 11, 6, 40).unwrap());
        expected.app = Some("zoom.us".into());
        assert_eq!(meeting, expected);
        assert_eq!(meeting.template, "decisions");
        let nulls: MeetingInfo = serde_json::from_str(
            r#"{"debut":"2026-11-18T11:06:40Z","app":null,"invites":null,"gabarit":null,"actions":null}"#,
        )
        .unwrap();
        assert_eq!(nulls, MeetingInfo::new(expected.start));
    }

    #[test]
    fn kept_title_tags_and_creation_date_win() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        let mut p = project("reunion.m4a", date(20, 10));
        library.save(p.clone()).unwrap();
        assert!(library.rename(p.id, "  Point d'équipe ").unwrap());
        assert!(!library.rename(p.id, "Point d'équipe").unwrap());
        assert!(!library.rename(p.id, "   ").unwrap());
        assert!(library
            .set_tags(p.id, &[" Budget ", "budget", "", "Client X"])
            .unwrap());

        // The screen sends its own state back: other text, no tag, a new date.
        p.segments[0] = p.segments[0].with_text("Bonjour à toutes");
        p.segments.push(Segment {
            favorite: true,
            ..Segment::new("Oui", 1000, 1500)
        });
        p.created = date(21, 8);
        p.modified = date(21, 9);
        library.save(p.clone()).unwrap();

        let reread = Library::open(dir.path()).unwrap();
        assert!(reread.unreadable().is_empty());
        let kept = reread.get(p.id).unwrap();
        assert_eq!(kept.title, "Point d'équipe");
        assert_eq!(kept.name, "reunion.m4a");
        assert_eq!(kept.tags.as_deref().unwrap(), ["Budget", "Client X"]);
        assert_eq!(kept.created, date(20, 10));
        assert_eq!(kept.modified, date(21, 9));
        assert_eq!(kept.segments[0].text, "Bonjour à toutes");
        assert!(kept.segments[1].favorite);
    }

    #[test]
    fn tags_search_filter_and_sort() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        let mut first = project("Point d'équipe", date(20, 10));
        first.segments = vec![
            Segment::new("Bonjour à toutes", 0, 900),
            Segment {
                favorite: true,
                ..Segment::new("Oui", 1000, 1500)
            },
        ];
        let other = project("autre.m4a", date(21, 10));
        let (id, other_id) = (first.id, other.id);
        library.save(first).unwrap();
        library.save(other).unwrap();

        let ids = |found: Vec<&Project>| found.iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(
            ids(library.filter("TOUTES", false, None, Sort::Modified)),
            [id]
        );
        assert_eq!(ids(library.filter("", true, None, Sort::Modified)), [id]);
        assert_eq!(
            library.filter("", false, None, Sort::Title)[0].title,
            "autre.m4a"
        );
        assert_eq!(
            ids(library.filter("", false, None, Sort::Modified)),
            [other_id, id]
        );

        library
            .set_tags(id, &[" Budget ", "budget", "", "Client X"])
            .unwrap();
        library.set_tags(other_id, &["BUDGET", "été"]).unwrap();
        assert_eq!(library.tags(), ["Budget", "Client X", "été"]);
        assert_eq!(
            library
                .filter("", false, Some("Budget"), Sort::Modified)
                .len(),
            2
        );
        assert_eq!(
            ids(library.filter("", false, Some("Client X"), Sort::Modified)),
            [id]
        );
        assert_eq!(
            ids(library.filter("client x", false, None, Sort::Modified)),
            [id]
        );
        // A filter left on a tag nothing carries any more is ignored.
        assert_eq!(
            library
                .filter("", false, Some("retirée"), Sort::Modified)
                .len(),
            2
        );

        assert!(library.add_tags(other_id, &["Client X", "RH"]).unwrap());
        assert_eq!(
            library.get(other_id).unwrap().tags.as_deref().unwrap(),
            ["Budget", "été", "Client X", "RH"]
        );
        library.set_tags(other_id, &["Budget", "été"]).unwrap();

        assert!(library.set_tags::<&str>(id, &[]).unwrap());
        assert_eq!(library.get(id).unwrap().tags, None);
        assert!(!library.has_tag("Client X"));
        assert_eq!(library.tags(), ["Budget", "été"]);
        assert!(!library.set_tags::<&str>(id, &[]).unwrap());
        assert!(!library.set_tags(Uuid::new_v4(), &["x"]).unwrap());
    }

    #[test]
    fn folded_search_rename_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path().join("recherche")).unwrap();
        let sentence =
            "Nous avons décidé de reporter la livraison à l'été prochain, après le point budget.";
        for n in 0..40 {
            let mut p = Project::new(
                format!("Réunion {n}"),
                "fr",
                date(1, 0) + chrono::Duration::minutes(n),
            );
            p.name = "Enregistrement".into();
            p.segments = (0..50)
                .map(|i| Segment::new(sentence, i * 1000, i * 1000 + 900))
                .collect();
            library.save(p).unwrap();
        }
        assert_eq!(
            library
                .filter("ETE PROCHAIN", false, None, Sort::Modified)
                .len(),
            40
        );
        assert_eq!(
            library
                .filter("réunion 7", false, None, Sort::Modified)
                .len(),
            1
        );
        assert_eq!(
            library
                .filter(" enregistrement ", false, None, Sort::Modified)
                .len(),
            40
        );
        assert!(library
            .filter("absent", false, None, Sort::Modified)
            .is_empty());

        // The last one written comes first; a reload sorts by date.
        let first = library.projects()[0].id;
        assert_eq!(library.projects()[0].title, "Réunion 39");
        library.rename(first, "Comité de pilotage").unwrap();
        assert_eq!(
            library.filter("pilotage", false, None, Sort::Modified)[0].id,
            first
        );

        let moved = library.delete(first).unwrap();
        assert!(library
            .filter("pilotage", false, None, Sort::Modified)
            .is_empty());
        assert!(!library.file(first).exists());
        assert_eq!(moved.parent().unwrap(), library.dir().join(TRASH_DIR));
        assert!(serde_json::from_slice::<Project>(&fs::read(&moved).unwrap()).is_ok());
        assert!(matches!(library.delete(first), Err(LibraryError::NotFound(id)) if id == first));

        // The trash is not read back as part of the library.
        let reread = Library::open(library.dir()).unwrap();
        assert_eq!(reread.projects().len(), 39);
        assert_eq!(reread.projects()[0].title, "Réunion 38");
        assert_eq!(reread.projects()[38].title, "Réunion 0");
    }

    #[test]
    fn deleting_twice_never_replaces_a_trashed_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        let p = project("Point", date(20, 10));
        library.save(p.clone()).unwrap();
        let first = library.delete(p.id).unwrap();
        library.save(p.clone()).unwrap();
        let second = library.delete(p.id).unwrap();
        assert_ne!(first, second);
        assert!(first.exists() && second.exists());
        assert!(second.to_string_lossy().ends_with("-2.json"));
    }

    #[test]
    fn damaged_file_is_reported_and_left_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        let p = project("Point", date(20, 10));
        library.save(p.clone()).unwrap();
        fs::write(dir.path().join("abime.json"), "pas du json").unwrap();
        fs::write(dir.path().join("voix.empreintes"), "{}").unwrap();
        library.reload().unwrap();
        assert_eq!(library.unreadable().len(), 1);
        assert_eq!(library.unreadable()[0].name, "abime.json");
        assert!(!library.unreadable()[0].error.is_empty());
        assert!(library.get(p.id).is_some());
        assert!(dir.path().join("abime.json").exists());
        // No temporary file is left behind by the writes.
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
    }

    #[test]
    fn missing_folder_is_an_empty_library() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("pas-encore")).unwrap();
        assert!(library.projects().is_empty() && library.unreadable().is_empty());
        assert_eq!(
            normalize_tags([" Été ", "ete", "", "ÉTÉ", "Hiver"]),
            ["Été", "Hiver"]
        );
    }

    /// Paths where two JSON values differ, with array ranks left out.
    fn differences(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for key in x.keys().chain(y.keys()) {
                    match (x.get(key), y.get(key)) {
                        (Some(p), Some(q)) => differences(&format!("{path}.{key}"), p, q, out),
                        (Some(_), None) => out.push(format!("{path}.{key} lost")),
                        _ => out.push(format!("{path}.{key} added")),
                    }
                }
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (p, q) in x.iter().zip(y) {
                    differences(&format!("{path}[]"), p, q, out);
                }
            }
            // 12 and 12.0 are one duration: Swift writes the first, serde the second.
            (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => {}
            _ if a != b => out.push(format!("{path} changed")),
            _ => {}
        }
    }

    /// Reads a real library of the Mac app without writing to it, and says
    /// only how much of it survives a round trip. Run with
    /// `KLYTHI_LIBRARY=<dir> cargo test real_library -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a real library in KLYTHI_LIBRARY"]
    fn real_library_is_read_and_written_back_the_same() {
        let dir = std::env::var("KLYTHI_LIBRARY").expect("KLYTHI_LIBRARY names the folder");
        let library = Library::open(&dir).unwrap();
        let mut changed = 0;
        for project in library.projects() {
            let original: Value =
                serde_json::from_slice(&fs::read(library.file(project.id)).unwrap()).unwrap();
            let written = serde_json::to_value(project).unwrap();
            // Where it differs, never what it says.
            let mut paths = Vec::new();
            differences("", &original, &written, &mut paths);
            if !paths.is_empty() {
                changed += 1;
                paths.sort();
                paths.dedup();
                println!("differs at {paths:?}");
            }
        }
        let meetings = library
            .projects()
            .iter()
            .filter(|p| p.meeting.is_some())
            .count();
        println!(
            "read {} ({} meetings), unreadable {}, changed by a round trip {}",
            library.projects().len(),
            meetings,
            library.unreadable().len(),
            changed
        );
        assert!(library.unreadable().is_empty());
        assert_eq!(changed, 0);
    }
}
