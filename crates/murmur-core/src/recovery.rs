//! A meeting stopped but not transcribed yet, noted in the folder of its
//! recording (`a-transcrire.json`). If the app quits before the end, the
//! next launch picks it up. Same file as the Mac app writes, where the date
//! of the meeting is a number of seconds since 2001-01-01 UTC.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::library::{
    default_template, null_as_default, template_or_default, write_atomic, Action, MeetingInfo,
};

/// Name of the note, in the folder that holds the track folders.
pub const FILE_NAME: &str = "a-transcrire.json";

/// 2001-01-01T00:00:00Z, the reference date of Foundation, in Unix seconds.
const REFERENCE_DATE: i64 = 978_307_200;

/// A track as the note keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptTrack {
    #[serde(rename = "etiquette")]
    pub label: String,
    /// Path relative to the folder of the recording, with a forward slash on
    /// every platform: "autres/2026-11-22_10-00-00.m4a".
    #[serde(rename = "chemin")]
    pub path: String,
    /// True when the voices of this track are to be told apart.
    #[serde(rename = "voix")]
    pub voice: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryNote {
    #[serde(rename = "titre")]
    pub title: String,
    #[serde(rename = "pistes")]
    pub tracks: Vec<KeptTrack>,
    /// Marks and note positions, in ms. Required on read, as in Swift.
    #[serde(rename = "reperes")]
    pub marks: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(
        rename = "reunion",
        default,
        skip_serializing_if = "Option::is_none",
        with = "meeting_since_2001"
    )]
    pub meeting: Option<MeetingInfo>,
}

/// `MeetingInfo` with its date as Foundation's default strategy writes it.
#[derive(Serialize, Deserialize)]
struct MeetingSince2001 {
    debut: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    invites: Vec<String>,
    #[serde(default = "default_template", deserialize_with = "template_or_default")]
    gabarit: String,
    #[serde(default, deserialize_with = "null_as_default")]
    actions: Vec<Action>,
}

mod meeting_since_2001 {
    use super::*;

    pub fn serialize<S: Serializer>(
        meeting: &Option<MeetingInfo>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        meeting
            .as_ref()
            .map(|m| MeetingSince2001 {
                debut: (m.start.timestamp() - REFERENCE_DATE) as f64
                    + f64::from(m.start.timestamp_subsec_nanos()) / 1e9,
                app: m.app.clone(),
                invites: m.guests.clone(),
                gabarit: m.template.clone(),
                actions: m.actions.clone(),
            })
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<MeetingInfo>, D::Error> {
        let Some(raw) = Option::<MeetingSince2001>::deserialize(d)? else {
            return Ok(None);
        };
        let whole = raw.debut.floor();
        let start = (raw.debut.is_finite() && whole.abs() < 1e15)
            .then(|| {
                let nanos = ((raw.debut - whole) * 1e9) as u32;
                DateTime::<Utc>::from_timestamp(
                    whole as i64 + REFERENCE_DATE,
                    nanos.min(999_999_999),
                )
            })
            .flatten()
            .ok_or_else(|| serde::de::Error::custom(format!("date out of range: {}", raw.debut)))?;
        Ok(Some(MeetingInfo {
            start,
            app: raw.app,
            guests: raw.invites,
            template: raw.gabarit,
            actions: raw.actions,
        }))
    }
}

/// Folder of a recording from one of its tracks: the one that holds the
/// track folders (`autres/`, `moi/`).
pub fn recording_dir(track: &Path) -> Option<&Path> {
    track.parent()?.parent()
}

/// Path of a track as the note keeps it: its last two components, joined by
/// a forward slash.
pub fn relative_track_path(track: &Path) -> Option<String> {
    let file = track.file_name()?.to_str()?;
    let folder = track.parent()?.file_name()?.to_str()?;
    Some(format!("{folder}/{file}"))
}

/// Writes the note in the folder of the recording.
pub fn keep(recording_dir: &Path, note: &RecoveryNote) -> Result<(), RecoveryError> {
    let path = recording_dir.join(FILE_NAME);
    let bytes = serde_json::to_vec(note).map_err(RecoveryError::Encode)?;
    write_atomic(&path, &bytes).map_err(|source| RecoveryError::Io { path, source })
}

/// Removes the note of a recording, once its transcription is done or
/// started by hand. A note already gone is not an error.
pub fn remove(recording_dir: &Path) -> Result<(), RecoveryError> {
    let path = recording_dir.join(FILE_NAME);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(RecoveryError::Io { path, source }),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    #[error("Note de reprise : {path} : {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Note de reprise non écrite : {0}")]
    Encode(#[source] serde_json::Error),
}

/// A track of a note, checked: the file exists under the recording and is
/// not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredTrack {
    pub label: String,
    pub path: PathBuf,
    pub voice: bool,
}

/// A meeting to pick up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    pub dir: PathBuf,
    pub note: RecoveryNote,
    pub tracks: Vec<RecoveredTrack>,
}

/// A note that could not be used. It has been removed, unless `reason` says
/// the removal failed; the audio stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discarded {
    pub note: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Recoveries {
    /// From the oldest recording to the most recent.
    pub recoveries: Vec<Recovery>,
    pub discarded: Vec<Discarded>,
}

/// Meetings to pick up under `root` (the folder of the recordings). A note
/// that cannot be read, or one of whose tracks is missing, empty or outside
/// its folder, is removed and listed in `discarded`. A missing `root` is
/// nothing to pick up.
pub fn read_all(root: &Path) -> Result<Recoveries, RecoveryError> {
    let io_error = |source| RecoveryError::Io {
        path: root.to_path_buf(),
        source,
    };
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Recoveries::default()),
        Err(e) => return Err(io_error(e)),
    };
    let mut dirs = Vec::new();
    for entry in entries {
        dirs.push(entry.map_err(io_error)?.path());
    }
    dirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

    let mut out = Recoveries::default();
    for dir in dirs {
        let file = dir.join(FILE_NAME);
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            // No note (or not a folder): nothing to pick up here.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                continue
            }
            Err(source) => return Err(RecoveryError::Io { path: file, source }),
        };
        match read_note(&dir, &bytes) {
            Ok((note, tracks)) => out.recoveries.push(Recovery { dir, note, tracks }),
            Err(mut reason) => {
                if let Err(e) = fs::remove_file(&file) {
                    reason += &format!(" (note non retirée : {e})");
                }
                out.discarded.push(Discarded { note: file, reason });
            }
        }
    }
    Ok(out)
}

fn read_note(dir: &Path, bytes: &[u8]) -> Result<(RecoveryNote, Vec<RecoveredTrack>), String> {
    let note: RecoveryNote =
        serde_json::from_slice(bytes).map_err(|e| format!("note illisible : {e}"))?;
    if note.tracks.is_empty() {
        return Err("note sans piste".to_string());
    }
    let mut tracks = Vec::with_capacity(note.tracks.len());
    for kept in &note.tracks {
        let parts: Vec<&str> = kept.path.split('/').collect();
        // Exactly "folder/file": nothing that could leave the recording, on
        // either platform (no "..", no backslash, no drive or stream colon).
        let inside = parts.len() == 2
            && parts
                .iter()
                .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['\\', ':']));
        if !inside {
            return Err(format!("piste hors du dossier : {}", kept.path));
        }
        let path = dir.join(parts[0]).join(parts[1]);
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() && meta.len() > 0 => tracks.push(RecoveredTrack {
                label: kept.label.clone(),
                path,
                voice: kept.voice,
            }),
            Ok(_) => return Err(format!("piste vide : {}", kept.path)),
            Err(e) => return Err(format!("piste absente : {} ({e})", kept.path)),
        }
    }
    Ok((note, tracks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::Value;

    fn recording(root: &Path, name: &str, tracks: &[&str]) -> PathBuf {
        let dir = root.join(name);
        for track in tracks {
            let path = dir.join(track);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "m4a").unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn note(tracks: &[(&str, &str, bool)]) -> RecoveryNote {
        RecoveryNote {
            title: "Hebdo".into(),
            tracks: tracks
                .iter()
                .map(|(label, path, voice)| KeptTrack {
                    label: label.to_string(),
                    path: path.to_string(),
                    voice: *voice,
                })
                .collect(),
            marks: vec![30_000, 65_000],
            notes: Some("1:05  Budget à revoir".into()),
            meeting: None,
        }
    }

    #[test]
    fn note_round_trips_with_the_swift_schema() {
        let root = tempfile::tempdir().unwrap();
        let dir = recording(
            root.path(),
            "2026-11-22_10-00-00",
            &[
                "autres/2026-11-22_10-00-00.m4a",
                "moi/2026-11-22_10-00-00.m4a",
            ],
        );
        let track = dir.join("autres").join("2026-11-22_10-00-00.m4a");
        assert_eq!(recording_dir(&track), Some(dir.as_path()));
        assert_eq!(
            relative_track_path(&track).unwrap(),
            "autres/2026-11-22_10-00-00.m4a"
        );

        let mut kept = note(&[
            ("Autres", "autres/2026-11-22_10-00-00.m4a", true),
            ("Moi", "moi/2026-11-22_10-00-00.m4a", false),
        ]);
        let mut meeting = MeetingInfo::new(Utc.with_ymd_and_hms(2026, 11, 22, 9, 0, 0).unwrap());
        meeting.app = Some("zoom.us".into());
        meeting.guests = vec!["Léa Martin".into()];
        kept.meeting = Some(meeting);
        keep(&dir, &kept).unwrap();

        let json: Value = serde_json::from_slice(&fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
        let keys = |v: &Value| {
            v.as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(keys(&json), "notes,pistes,reperes,reunion,titre");
        assert_eq!(keys(&json["pistes"][0]), "chemin,etiquette,voix");
        assert_eq!(keys(&json["reunion"]), "actions,app,debut,gabarit,invites");
        // Seconds since 2001-01-01, not an ISO string.
        assert_eq!(json["reunion"]["debut"].as_f64().unwrap(), 817_030_800.0);

        let read = read_all(root.path()).unwrap();
        assert!(read.discarded.is_empty());
        assert_eq!(read.recoveries.len(), 1);
        assert_eq!(read.recoveries[0].note, kept);
        assert_eq!(read.recoveries[0].dir, dir);
        let found: Vec<(&str, bool)> = read.recoveries[0]
            .tracks
            .iter()
            .map(|t| (t.label.as_str(), t.voice))
            .collect();
        assert_eq!(found, [("Autres", true), ("Moi", false)]);
        assert_eq!(read.recoveries[0].tracks[0].path, track);

        remove(&dir).unwrap();
        remove(&dir).unwrap();
        assert!(read_all(root.path()).unwrap().recoveries.is_empty());
    }

    #[test]
    fn reads_a_note_written_by_the_mac() {
        let root = tempfile::tempdir().unwrap();
        let dir = recording(root.path(), "a", &["autres/a.m4a"]);
        fs::write(
            dir.join(FILE_NAME),
            r#"{"titre":"","pistes":[{"etiquette":"Autres","chemin":"autres\/a.m4a","voix":true}],"reperes":[],"reunion":{"debut":817030800.25,"invites":[],"gabarit":"equipe","actions":[]}}"#,
        )
        .unwrap();
        let read = read_all(root.path()).unwrap();
        let meeting = read.recoveries[0].note.meeting.as_ref().unwrap();
        assert_eq!(
            meeting.start,
            Utc.with_ymd_and_hms(2026, 11, 22, 9, 0, 0).unwrap()
                + chrono::Duration::milliseconds(250)
        );
        assert_eq!(meeting.template, "equipe");
        assert_eq!(read.recoveries[0].note.notes, None);
    }

    #[test]
    fn refused_notes_are_discarded_and_removed() {
        let root = tempfile::tempdir().unwrap();
        let here = root.path().join("enregistrements");
        fs::write(root.path().join("secret.m4a"), "x").unwrap();
        for (name, content) in [
            ("a", "pas du json".to_string()),
            ("b", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"../../secret.m4a","voix":true}],"reperes":[]}"#.to_string()),
            ("c", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"autres/absente.m4a","voix":true}],"reperes":[]}"#.to_string()),
            ("d", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"autres/..\\secret.m4a","voix":true}],"reperes":[]}"#.to_string()),
            ("e", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"autres/vide.m4a","voix":true}],"reperes":[]}"#.to_string()),
            ("f", r#"{"titre":"x","pistes":[],"reperes":[]}"#.to_string()),
            ("g", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"autres/a.m4a","voix":true}]}"#.to_string()),
            ("h", r#"{"titre":"x","pistes":[{"etiquette":"Autres","chemin":"autres/a.m4a","voix":true},{"etiquette":"Moi","chemin":"moi/a.m4a","voix":false}],"reperes":[]}"#.to_string()),
        ] {
            let dir = recording(&here, name, &["autres/a.m4a"]);
            fs::write(dir.join("autres").join("vide.m4a"), "").unwrap();
            fs::write(dir.join(FILE_NAME), content).unwrap();
        }
        recording(&here, "sans-note", &["autres/a.m4a"]);
        fs::write(here.join("fichier.txt"), "x").unwrap();

        let read = read_all(&here).unwrap();
        assert!(read.recoveries.is_empty(), "{:?}", read.recoveries);
        assert_eq!(read.discarded.len(), 8);
        assert!(read.discarded[1].reason.contains("hors du dossier"));
        assert!(read.discarded[2].reason.contains("absente"));
        assert!(read.discarded[3].reason.contains("hors du dossier"));
        assert!(read.discarded[4].reason.contains("vide"));
        for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            assert!(!here.join(name).join(FILE_NAME).exists(), "{name}");
            assert!(
                here.join(name).join("autres").join("a.m4a").exists(),
                "audio of {name}"
            );
        }
        assert!(read_all(&here).unwrap().discarded.is_empty());
        assert_eq!(
            read_all(&root.path().join("absent")).unwrap(),
            Recoveries::default()
        );
    }

    #[test]
    fn oldest_recording_first() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "2026-11-22_10-00-00",
            "2026-11-20_09-00-00",
            "2026-11-21_18-30-00",
        ] {
            let dir = recording(root.path(), name, &["autres/a.m4a"]);
            keep(&dir, &note(&[("Autres", "autres/a.m4a", true)])).unwrap();
        }
        let read = read_all(root.path()).unwrap();
        let names: Vec<String> = read
            .recoveries
            .iter()
            .map(|r| r.dir.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "2026-11-20_09-00-00",
                "2026-11-21_18-30-00",
                "2026-11-22_10-00-00"
            ]
        );
    }
}
