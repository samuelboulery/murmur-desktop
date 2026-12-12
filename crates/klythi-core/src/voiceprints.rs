//! The memory of voices: a voice named once ("Intervenant 2" renamed
//! "Claire") is kept under that name and recognized in the next
//! transcriptions. Ported from Empreintes.swift; the file, `voix.empreintes`
//! next to the transcriptions, is the Mac's, both ways.
//!
//! Learning does not follow the gesture of renaming but the state of the
//! transcription: at each save, the name carried by the segments of a voice
//! says whose it is ([`Store::synchronize`]). An undo, a merge or a segment
//! given to someone else are followed with no code of their own.
//!
//! The preference that turns the memory off (`reconnaitreVoix` on the Mac)
//! belongs to the caller: off, it calls nothing here.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::actions::SPEAKER_PREFIX;
use crate::library::{write_atomic, Segment};
use crate::voices::{embedding_ranges, labels, similarity, voice_count, Embedding, Turn};

/// Name of the file, in the folder of the library, which does not read it.
pub const FILE_NAME: &str = "voix.empreintes";
/// The model the Mac computes its vectors with (`Locuteurs.voix.id`). The
/// vectors of two models do not compare: another model starts from nothing.
pub const MODEL: &str = "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx";

/// Cosine above which a voice is that of a known person (`seuil`,
/// Empreintes.swift).
pub const THRESHOLD: f32 = 0.55;
/// Lead required over the second closest person (`marge`, Empreintes.swift).
pub const MARGIN: f32 = 0.1;
/// A person names a second voice of a transcription at this level only: the
/// helper sometimes splits a voice in two, and lower, two people with close
/// voices would get one name (`seuilDouble`, Empreintes.swift).
pub const DOUBLE_THRESHOLD: f32 = 0.75;
/// Vectors kept per person, the most recent (`parPersonne`,
/// Empreintes.swift).
pub const PER_PERSON: usize = 8;
/// Transcriptions whose voices can still be learned (`projetsGardes`,
/// Empreintes.swift).
pub const KEPT_PROJECTS: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum VoiceprintError {
    #[error("Mémoire des voix illisible ({path}) : {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Mémoire des voix illisible ({path}) : {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("Mémoire des voix non gardée ({path}) : {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Mémoire des voix non gardée : {0}")]
    Encode(#[source] serde_json::Error),
}

/// A voice of a transcription: its vector, the ranges that gave it and the
/// name klythi set on it (`Voix`, Empreintes.swift).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    #[serde(rename = "numero")]
    pub number: i64,
    #[serde(rename = "vecteur", with = "base64_floats")]
    pub vector: Embedding,
    /// `[start, end]` pairs, in milliseconds.
    #[serde(rename = "plages")]
    pub ranges: Vec<Vec<i64>>,
    /// The name klythi gave: "Intervenant n", the label of the track, the
    /// guest or the person recognized. While the transcription still
    /// carries it, it teaches nothing. Absent from the file when `None`.
    #[serde(rename = "initiale", default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    /// A single voice and a single guest: the name holds without a gesture.
    #[serde(rename = "sure")]
    pub sure: bool,
}

/// The voices of one transcription (`Projet`, Empreintes.swift).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectVoices {
    #[serde(serialize_with = "upper_uuid")]
    pub id: Uuid,
    /// Seconds since 2001, see [`apple_seconds`].
    pub date: f64,
    #[serde(rename = "voix")]
    pub voices: Vec<Voice>,
}

/// One vector learned for a person (`Apprise`, Empreintes.swift).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Learned {
    #[serde(rename = "projet", serialize_with = "upper_uuid")]
    pub project: Uuid,
    #[serde(rename = "voix")]
    pub voice: i64,
    #[serde(rename = "vecteur", with = "base64_floats")]
    pub vector: Embedding,
    /// Seconds since 2001, see [`apple_seconds`].
    pub date: f64,
}

/// The whole memory, as the file holds it (`Depot`, Empreintes.swift). The
/// three keys are required on read, as in the Swift decoder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(rename = "modele")]
    pub model: String,
    /// By name of the person.
    #[serde(rename = "personnes")]
    pub people: BTreeMap<String, Vec<Learned>>,
    #[serde(rename = "projets")]
    pub projects: Vec<ProjectVoices>,
}

/// A date as Foundation's default JSON encoder writes it: seconds since
/// 2001-01-01T00:00:00Z, with a fraction.
pub fn apple_seconds(date: DateTime<Utc>) -> f64 {
    date.timestamp_micros() as f64 / 1e6 - 978_307_200.0
}

/// Foundation writes a UUID in uppercase; any case reads back
/// (as `library::upper_uuid`).
fn upper_uuid<S: Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(id.as_hyphenated().encode_upper(&mut Uuid::encode_buffer()))
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base 64 with padding, as Foundation writes a `Data` in JSON.
fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut group = 0u32;
        for (i, &byte) in chunk.iter().enumerate() {
            group |= u32::from(byte) << (16 - 8 * i);
        }
        for i in 0..4 {
            if i <= chunk.len() {
                text.push(ALPHABET[(group >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// `None` for a character that is not of the alphabet.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut held) = (0u32, 0u32);
    for character in text.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|&a| a == character)?;
        bits = (bits << 6 | value as u32) & 0xFFFF;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    Some(bytes)
}

/// A vector in the file: its 32-bit floats, little-endian, in base 64
/// (`donnees` and `flottants`, Empreintes.swift).
mod base64_floats {
    use super::*;

    pub fn serialize<S: Serializer>(vector: &[f32], s: S) -> Result<S::Ok, S::Error> {
        let bytes: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
        s.serialize_str(&to_base64(&bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        let text = String::deserialize(d)?;
        let bytes = from_base64(&text)
            .ok_or_else(|| serde::de::Error::custom("a vector that is not base 64"))?;
        // Trailing bytes short of a float are left out, as `flottants` does.
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect())
    }
}

/// Person of each voice recognized: the closest, above [`THRESHOLD`] and
/// clearly ahead of the next ([`MARGIN`]). A person names the voice most
/// like theirs, and others at [`DOUBLE_THRESHOLD`] only (`rapprocher`,
/// Empreintes.swift).
pub fn match_voices(
    voices: &BTreeMap<i64, Embedding>,
    known: &BTreeMap<String, Vec<Embedding>>,
) -> BTreeMap<i64, String> {
    let mut candidates: Vec<(f32, i64, &str)> = Vec::new();
    for (&voice, vector) in voices {
        let mut scores: Vec<(f32, &str)> = known
            .iter()
            .map(|(name, theirs)| {
                let best = theirs.iter().map(|other| similarity(vector, other));
                (best.reduce(f32::max).unwrap_or(0.0), name.as_str())
            })
            .collect();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        let Some(&(best, name)) = scores.first() else {
            continue;
        };
        let second = scores.get(1).map_or(0.0, |score| score.0);
        if best >= THRESHOLD && best - second >= MARGIN {
            candidates.push((best, voice, name));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut recognized: BTreeMap<i64, String> = BTreeMap::new();
    for (score, voice, name) in candidates {
        if score >= DOUBLE_THRESHOLD || !recognized.values().any(|taken| taken == name) {
            recognized.insert(voice, name.to_string());
        }
    }
    recognized
}

/// Name carried by the segments that cover `ranges` the most; `None` when
/// the part without a name wins (`nomActuel`, Empreintes.swift).
pub fn current_name(ranges: &[Vec<i64>], segments: &[Segment]) -> Option<String> {
    let mut time: BTreeMap<Option<&str>, i64> = BTreeMap::new();
    for segment in segments {
        for range in ranges.iter().filter(|range| range.len() == 2) {
            let common = segment.end.min(range[1]) - segment.start.max(range[0]);
            if common > 0 {
                *time.entry(segment.speaker.as_deref()).or_insert(0) += common;
            }
        }
    }
    // Between two that cover as much, the first in name order, no name first.
    time.into_iter()
        .rev()
        .max_by_key(|&(_, covered)| covered)
        .and_then(|(name, _)| name)
        .map(str::to_string)
}

impl Store {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            people: BTreeMap::new(),
            projects: Vec::new(),
        }
    }

    /// The vectors of each known person (`connus`, Empreintes.swift).
    pub fn known(&self) -> BTreeMap<String, Vec<Embedding>> {
        self.people
            .iter()
            .map(|(name, learned)| {
                let vectors = learned.iter().map(|l| l.vector.clone()).collect();
                (name.clone(), vectors)
            })
            .collect()
    }

    /// Keeps the voices of a transcription whose voices were just told
    /// apart. What an earlier pass on the same transcription had taught
    /// falls: its voice numbers no longer hold (`noter`, Empreintes.swift).
    pub fn note(&mut self, project: Uuid, voices: Vec<Voice>, now: DateTime<Utc>) {
        self.remove(|learned| learned.project == project);
        self.projects.retain(|p| p.id != project);
        self.projects.push(ProjectVoices {
            id: project,
            date: apple_seconds(now),
            voices,
        });
        if self.projects.len() > KEPT_PROJECTS {
            self.projects.drain(..self.projects.len() - KEPT_PROJECTS);
        }
    }

    /// After [`crate::voices::names`]: the same names, where each voice
    /// recognized carries that of its person, and the people recognized.
    /// Notes the voices of the transcription for what is learned later
    /// (`nommer`, Empreintes.swift).
    ///
    /// `turns`: those the names came from. `vectors`: one per voice, over
    /// [`embedding_ranges`] of these turns; a voice without a range there
    /// is too short and is left out. `alone`: as given to `names`. `guest`:
    /// the only guest of the meeting, whose name a lone voice takes.
    #[allow(clippy::too_many_arguments)] // The arguments of `nommer`, plus the date.
    pub fn name_voices(
        &mut self,
        project: Uuid,
        names: Vec<Option<String>>,
        turns: &[Turn],
        vectors: &BTreeMap<i64, Embedding>,
        alone: Option<&str>,
        guest: Option<&str>,
        now: DateTime<Utc>,
    ) -> (Vec<Option<String>>, Vec<String>) {
        let ranges = embedding_ranges(turns);
        let vectors: BTreeMap<i64, Embedding> = vectors
            .iter()
            .filter(|(voice, _)| ranges.contains_key(voice))
            .map(|(&voice, vector)| (voice, vector.clone()))
            .collect();
        if ranges.is_empty() {
            return (names, Vec::new());
        }
        let placed = labels(turns, alone);
        let recognized = match_voices(&vectors, &self.known());
        let one = voice_count(turns) == 1;
        let voices = vectors
            .into_iter()
            .map(|(voice, vector)| Voice {
                number: voice,
                vector,
                ranges: ranges
                    .get(&voice)
                    .map(|spans| spans.iter().map(|s| vec![s.start, s.end]).collect())
                    .unwrap_or_default(),
                initial: recognized.get(&voice).or(placed.get(&voice)).cloned(),
                sure: !recognized.contains_key(&voice)
                    && one
                    && guest.is_some()
                    && placed.get(&voice).map(String::as_str) == guest,
            })
            .collect();
        self.note(project, voices, now);

        // A single voice without a label has a name on no segment: it takes
        // them all.
        if one {
            if let Some(name) = recognized.values().next() {
                let all = names.iter().map(|_| Some(name.clone())).collect();
                return (all, vec![name.clone()]);
            }
        }
        let mut replacement: BTreeMap<&str, &str> = BTreeMap::new();
        for (voice, name) in &recognized {
            if let Some(label) = placed.get(voice) {
                replacement.entry(label).or_insert(name);
            }
        }
        let names = names
            .into_iter()
            .map(|name| {
                name.map(|name| match replacement.get(name.as_str()) {
                    Some(person) => person.to_string(),
                    None => name,
                })
            })
            .collect();
        let mut people: Vec<String> = recognized.into_values().collect();
        people.sort();
        (names, people)
    }

    /// Brings what is learned from a transcription in line with the names
    /// it carries now; to call at each save of it. A voice is learned when
    /// its name is not a numbered one and is not the one klythi gave it,
    /// unless that one was sure (`synchroniser`, Empreintes.swift).
    pub fn synchronize(&mut self, project: Uuid, segments: &[Segment], now: DateTime<Utc>) {
        let Some(voices) = self
            .projects
            .iter()
            .find(|p| p.id == project)
            .map(|p| p.voices.clone())
        else {
            return;
        };
        let numbered = format!("{SPEAKER_PREFIX} ");
        for voice in voices {
            let name = current_name(&voice.ranges, segments);
            let learn = name.as_deref().is_some_and(|name| {
                !name.starts_with(&numbered)
                    && (Some(name) != voice.initial.as_deref() || voice.sure)
            });
            let number = voice.number;
            let its = |learned: &Learned| learned.project == project && learned.voice == number;
            let already = name
                .as_ref()
                .and_then(|name| self.people.get(name))
                .is_some_and(|learned| learned.iter().any(its));
            if learn && already {
                continue;
            }
            self.remove(its);
            let Some(name) = name.filter(|_| learn) else {
                continue;
            };
            let learned = self.people.entry(name).or_default();
            learned.push(Learned {
                project,
                voice: number,
                vector: voice.vector,
                date: apple_seconds(now),
            });
            keep_latest(learned);
        }
    }

    /// Forgets a person. The voices that had taught it also leave their
    /// transcriptions: a save of one of them, where the name still stands,
    /// does not teach it again (`oublier`, Empreintes.swift).
    pub fn forget(&mut self, name: &str) {
        let learned = self.people.remove(name).unwrap_or_default();
        self.detach(&learned);
    }

    /// Gives the vectors of `old` to `new`, which keeps its own, the most
    /// recent [`PER_PERSON`] of both. `false` when there is nothing to do.
    ///
    /// Not on the Mac, which only forgets. The voices moved leave their
    /// transcriptions, as in [`Store::forget`]: a save of one of them,
    /// where the old name still stands, would otherwise take them back.
    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        let new = new.trim();
        if new.is_empty() || new == old {
            return false;
        }
        let Some(moved) = self.people.remove(old) else {
            return false;
        };
        self.detach(&moved);
        let learned = self.people.entry(new.to_string()).or_default();
        learned.extend(moved);
        learned.sort_by(|a, b| a.date.total_cmp(&b.date));
        keep_latest(learned);
        true
    }

    fn detach(&mut self, learned: &[Learned]) {
        for one in learned {
            for project in self.projects.iter_mut().filter(|p| p.id == one.project) {
                project.voices.retain(|voice| voice.number != one.voice);
            }
        }
    }

    fn remove(&mut self, condition: impl Fn(&Learned) -> bool) {
        self.people.retain(|_, learned| {
            learned.retain(|one| !condition(one));
            !learned.is_empty()
        });
    }

    /// The memory kept in `path`, for the vectors of `model`. No file: an
    /// empty memory. A file of another model: an empty memory too, which
    /// the next write puts in its place, as on the Mac.
    ///
    /// A file that cannot be read is an error, where the Mac starts from
    /// nothing and then writes over it: nothing here overwrites a memory it
    /// could not read.
    pub fn load(path: &Path, model: &str) -> Result<Self, VoiceprintError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::new(model)),
            Err(source) => {
                return Err(VoiceprintError::Read {
                    path: path.to_path_buf(),
                    source,
                })
            }
        };
        let read: Self =
            serde_json::from_slice(&bytes).map_err(|source| VoiceprintError::Decode {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(if read.model == model {
            read
        } else {
            Self::new(model)
        })
    }

    /// Writes the memory through a temporary file, then a rename: a reader
    /// never sees half of it.
    pub fn save(&self, path: &Path) -> Result<(), VoiceprintError> {
        let bytes = serde_json::to_vec(self).map_err(VoiceprintError::Encode)?;
        let failed = |source| VoiceprintError::Write {
            path: path.to_path_buf(),
            source,
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(failed)?;
        }
        write_atomic(path, &bytes).map_err(failed)
    }
}

fn keep_latest(learned: &mut Vec<Learned>) {
    if learned.len() > PER_PERSON {
        learned.drain(..learned.len() - PER_PERSON);
    }
}

/// Applies `change` to the memory of `path` and writes it if it changed
/// (`modifier`, Empreintes.swift). Returns the memory as it is now.
pub fn modify(
    path: &Path,
    model: &str,
    change: impl FnOnce(&mut Store),
) -> Result<Store, VoiceprintError> {
    let before = Store::load(path, model)?;
    let mut after = before.clone();
    change(&mut after);
    if after != before {
        after.save(path)?;
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::{json, Value};

    const CLAIRE: [f32; 3] = [1.0, 0.0, 0.0];
    const MARC: [f32; 3] = [0.0, 1.0, 0.0];

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 27, 10, 0, 0).unwrap()
    }

    fn voices(list: &[(i64, &[f32])]) -> BTreeMap<i64, Embedding> {
        list.iter().map(|&(n, v)| (n, v.to_vec())).collect()
    }

    fn known(list: &[(&str, &[&[f32]])]) -> BTreeMap<String, Vec<Embedding>> {
        list.iter()
            .map(|&(name, vectors)| {
                (
                    name.to_string(),
                    vectors.iter().map(|v| v.to_vec()).collect(),
                )
            })
            .collect()
    }

    fn recognized(list: &[(i64, &str)]) -> BTreeMap<i64, String> {
        list.iter()
            .map(|&(n, name)| (n, name.to_string()))
            .collect()
    }

    fn segment(start: i64, end: i64, speaker: Option<&str>) -> Segment {
        let mut segment = Segment::new("x", start, end);
        segment.speaker = speaker.map(str::to_string);
        segment
    }

    fn voice(number: i64, vector: &[f32], start: i64, initial: Option<&str>, sure: bool) -> Voice {
        Voice {
            number,
            vector: vector.to_vec(),
            ranges: vec![vec![start, start + 1000]],
            initial: initial.map(str::to_string),
            sure,
        }
    }

    fn two_people() -> BTreeMap<String, Vec<Embedding>> {
        known(&[("Claire", &[&CLAIRE]), ("Marc", &[&MARC, &[0.0, 0.9, 0.1]])])
    }

    #[test]
    fn a_known_voice_is_found_and_an_unknown_one_is_not_confused() {
        let heard = voices(&[
            (0, &[0.9, 0.1, 0.0]),
            (1, &[0.0, 0.2, 1.0]),
            (2, &[0.1, 1.0, 0.0]),
        ]);
        assert_eq!(
            match_voices(&heard, &two_people()),
            recognized(&[(0, "Claire"), (2, "Marc")])
        );
        assert!(match_voices(&voices(&[(0, &CLAIRE)]), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn two_people_as_close_give_no_name() {
        assert!(match_voices(&voices(&[(0, &[1.0, 1.0, 0.0])]), &two_people()).is_empty());
    }

    #[test]
    fn a_person_names_a_second_voice_only_when_very_close() {
        // Under the double threshold: the closest voice alone.
        let claire = known(&[("Claire", &[&CLAIRE])]);
        let heard = voices(&[(0, &[0.7, 0.7, 0.2]), (1, &[1.0, 0.05, 0.0])]);
        assert_eq!(match_voices(&heard, &claire), recognized(&[(1, "Claire")]));
        // A voice the helper split in two: both halves take the name.
        let halves = voices(&[(0, &[0.8, 0.2, 0.0]), (1, &[1.0, 0.05, 0.0])]);
        assert_eq!(
            match_voices(&halves, &two_people()),
            recognized(&[(0, "Claire"), (1, "Claire")])
        );
    }

    #[test]
    fn the_current_name_is_the_one_that_covers_the_ranges_most() {
        let ranges = [vec![0, 1000], vec![2000, 3000]];
        let segments = [
            segment(0, 900, Some("Claire")),
            segment(900, 1200, Some("Marc")),
            segment(2000, 2500, None),
        ];
        assert_eq!(current_name(&ranges, &segments).as_deref(), Some("Claire"));
        let unnamed = [segment(0, 800, None), segment(800, 1000, Some("Marc"))];
        assert_eq!(current_name(&ranges[..1], &unnamed), None);
        assert_eq!(current_name(&ranges[..1], &[]), None);
        // As much without a name as with one: no name.
        let even = [segment(0, 500, Some("Marc")), segment(500, 1000, None)];
        assert_eq!(current_name(&ranges[..1], &even), None);
    }

    /// The store of `Empreintes.verifier`: two numbered voices of a project.
    fn noted(project: Uuid) -> Store {
        let mut store = Store::new(MODEL);
        store.note(
            project,
            vec![
                voice(0, &CLAIRE, 0, Some("Intervenant 1"), false),
                voice(1, &MARC, 1000, Some("Intervenant 2"), false),
            ],
            now(),
        );
        store
    }

    fn named(first: &str, second: &str) -> [Segment; 2] {
        [
            segment(0, 1000, Some(first)),
            segment(1000, 2000, Some(second)),
        ]
    }

    #[test]
    fn learning_follows_the_names_the_transcription_carries() {
        let (project, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut store = noted(project);
        store.synchronize(project, &named("Intervenant 1", "Intervenant 2"), now());
        assert!(
            store.people.is_empty(),
            "nothing while the names are klythi's"
        );

        store.synchronize(project, &named("Claire", "Intervenant 2"), now());
        assert_eq!(store.known(), known(&[("Claire", &[&CLAIRE])]));
        let learned = store.clone();
        store.synchronize(project, &named("Claire", "Intervenant 2"), now());
        assert_eq!(store, learned, "same state: nothing to write");

        // The renaming undone, then given to the other voice.
        store.synchronize(project, &named("Intervenant 1", "Claire"), now());
        assert_eq!(store.known(), known(&[("Claire", &[&MARC])]));
        // Two voices merged under one name: two vectors.
        store.synchronize(project, &named("Claire", "Claire"), now());
        assert_eq!(store.known()["Claire"].len(), 2);

        // A voice recognized is not learned again; a lone guest is, without
        // a gesture.
        store.note(
            other,
            vec![
                voice(0, &CLAIRE, 0, Some("Claire"), false),
                voice(1, &MARC, 1000, Some("Jeanne"), true),
            ],
            now(),
        );
        store.synchronize(other, &named("Claire", "Jeanne"), now());
        assert_eq!(store.known()["Claire"].len(), 2);
        assert_eq!(store.known()["Jeanne"], [MARC.to_vec()]);

        // Voices told apart again: what the first pass taught falls.
        store.note(
            project,
            vec![voice(0, &CLAIRE, 0, Some("Intervenant 1"), false)],
            now(),
        );
        assert!(!store.people.contains_key("Claire"));
        assert_eq!(store.known()["Jeanne"], [MARC.to_vec()]);

        // A person forgotten is not learned again at the next save.
        store.forget("Jeanne");
        store.synchronize(other, &named("Claire", "Jeanne"), now());
        assert!(store.people.is_empty());
    }

    #[test]
    fn projects_and_vectors_per_person_are_bounded() {
        let mut store = Store::new(MODEL);
        for i in 0..(KEPT_PROJECTS as i64 + 5) {
            store.note(
                Uuid::new_v4(),
                vec![voice(0, &CLAIRE, i, None, false)],
                now(),
            );
        }
        assert_eq!(store.projects.len(), KEPT_PROJECTS);

        let mut store = Store::new(MODEL);
        for i in 0..(PER_PERSON + 3) {
            let id = Uuid::new_v4();
            let vector = [i as f32, 1.0, 0.0];
            store.note(
                id,
                vec![voice(0, &vector, 0, Some("Intervenant 1"), false)],
                now(),
            );
            store.synchronize(id, &[segment(0, 1000, Some("Claire"))], now());
        }
        let claire = &store.known()["Claire"];
        assert_eq!(claire.len(), PER_PERSON);
        assert_eq!(
            claire.last(),
            Some(&vec![(PER_PERSON + 2) as f32, 1.0, 0.0]),
            "the most recent are kept"
        );
    }

    #[test]
    fn renaming_a_person_moves_the_vectors_for_good() {
        let project = Uuid::new_v4();
        let mut store = noted(project);
        store.synchronize(project, &named("Claire", "Marc"), now());
        assert!(!store.rename("Claire", " "));
        assert!(!store.rename("Claire", "Claire"));
        assert!(!store.rename("Personne", "Quelqu'un"));

        assert!(store.rename("Claire", " Claire Martin "));
        assert_eq!(
            store.known(),
            known(&[("Claire Martin", &[&CLAIRE]), ("Marc", &[&MARC])])
        );
        // The transcription still says "Claire": its save takes nothing back.
        store.synchronize(project, &named("Claire", "Marc"), now());
        assert_eq!(
            store.known(),
            known(&[("Claire Martin", &[&CLAIRE]), ("Marc", &[&MARC])])
        );
        // Towards a known person: one person, both vectors.
        assert!(store.rename("Marc", "Claire Martin"));
        assert_eq!(store.known()["Claire Martin"].len(), 2);
        assert_eq!(store.people.len(), 1);
    }

    fn turn(start: i64, end: i64, speaker: i64) -> Turn {
        Turn::new(start, end, speaker)
    }

    /// Claire is known from an earlier meeting.
    fn knowing_claire() -> Store {
        let earlier = Uuid::new_v4();
        let mut store = Store::new(MODEL);
        store.note(
            earlier,
            vec![voice(0, &CLAIRE, 0, Some("Intervenant 1"), false)],
            now(),
        );
        store.synchronize(earlier, &[segment(0, 1000, Some("Claire"))], now());
        store
    }

    #[test]
    fn a_voice_named_before_takes_its_name_back() {
        let mut store = knowing_claire();
        let project = Uuid::new_v4();
        // Voice 4 speaks most (Intervenant 1) and is unknown; voice 1 is
        // Claire; voice 2 says one second, too little for a vector.
        let turns = [
            turn(0, 10_000, 4),
            turn(10_000, 16_000, 1),
            turn(16_000, 17_000, 2),
        ];
        let numbered: Vec<Option<String>> = ["Intervenant 1", "Intervenant 2", "Intervenant 3"]
            .iter()
            .map(|name| Some(name.to_string()))
            .chain([None])
            .collect();
        let vectors = voices(&[(4, &MARC), (1, &[0.95, 0.05, 0.0]), (2, &CLAIRE)]);
        let (names, people) =
            store.name_voices(project, numbered, &turns, &vectors, None, None, now());
        assert_eq!(
            names,
            [
                Some("Intervenant 1".to_string()),
                Some("Claire".to_string()),
                Some("Intervenant 3".to_string()),
                None
            ]
        );
        assert_eq!(people, ["Claire"]);

        let noted = &store.projects.last().unwrap().voices;
        assert_eq!(noted.len(), 2, "the voice too short is not noted");
        assert_eq!(noted[0].number, 1);
        assert_eq!(noted[0].initial.as_deref(), Some("Claire"));
        assert_eq!(noted[0].ranges, [vec![10_000, 16_000]]);
        assert_eq!(noted[1].initial.as_deref(), Some("Intervenant 1"));
        assert!(noted.iter().all(|voice| !voice.sure));

        // The name klythi gave teaches nothing; naming the other voice does.
        let said = [
            segment(0, 10_000, Some("Intervenant 1")),
            segment(10_000, 16_000, Some("Claire")),
        ];
        let before = store.clone();
        store.synchronize(project, &said, now());
        assert_eq!(store, before);
        let said = [
            segment(0, 10_000, Some("Marc")),
            segment(10_000, 16_000, Some("Claire")),
        ];
        store.synchronize(project, &said, now());
        assert_eq!(store.known()["Marc"], [MARC.to_vec()]);
        assert_eq!(store.known()["Claire"].len(), 1);
    }

    #[test]
    fn a_lone_voice_takes_every_segment_or_the_name_of_the_only_guest() {
        let one = [turn(0, 5000, 3)];
        let unnamed = vec![None, None];

        // Known: every segment is hers, even without a label.
        let mut store = knowing_claire();
        let (names, people) = store.name_voices(
            Uuid::new_v4(),
            unnamed.clone(),
            &one,
            &voices(&[(3, &CLAIRE)]),
            None,
            None,
            now(),
        );
        assert_eq!(
            names,
            [Some("Claire".to_string()), Some("Claire".to_string())]
        );
        assert_eq!(people, ["Claire"]);

        // Unknown, one guest: the name is sure and learned at the first save.
        let project = Uuid::new_v4();
        let guest = vec![Some("Jeanne".to_string())];
        let (names, people) = store.name_voices(
            project,
            guest.clone(),
            &one,
            &voices(&[(3, &MARC)]),
            Some("Jeanne"),
            Some("Jeanne"),
            now(),
        );
        assert_eq!((names, people), (guest, vec![]));
        assert!(store.projects.last().unwrap().voices[0].sure);
        store.synchronize(project, &[segment(0, 5000, Some("Jeanne"))], now());
        assert_eq!(store.known()["Jeanne"], [MARC.to_vec()]);

        // Nothing long enough to listen to: names as they are, nothing noted.
        let mut store = Store::new(MODEL);
        let brief = [turn(0, 2000, 0)];
        let (names, _) = store.name_voices(
            project,
            unnamed.clone(),
            &brief,
            &voices(&[(0, &CLAIRE)]),
            None,
            None,
            now(),
        );
        assert_eq!(names, unnamed);
        assert!(store.projects.is_empty());
    }

    #[test]
    fn vectors_are_little_endian_floats_in_base_64() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(from_base64(&to_base64(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(to_base64(b"foob"), "Zm9vYg==");
        assert_eq!(from_base64("Zm9v*g=="), None);

        let written = serde_json::to_value(voice(0, &CLAIRE, 0, None, false)).unwrap();
        assert_eq!(written["vecteur"], "AACAPwAAAAAAAAAA");
        assert!(written.get("initiale").is_none());
        // Foundation escapes the slash.
        let read: Voice = serde_json::from_str(
            r#"{"numero":2,"vecteur":"\/\/9\/fw==","plages":[[0,10]],"sure":false}"#,
        )
        .unwrap();
        assert_eq!(read.vector, [f32::MAX]);
        let bits: Vec<f32> = vec![0.25, -3.0, 1e-9];
        let back: Voice =
            serde_json::from_value(serde_json::to_value(voice(0, &bits, 0, None, false)).unwrap())
                .unwrap();
        assert_eq!(back.vector, bits);
    }

    /// A file as the Mac writes it.
    const MAC_FILE: &str = r#"{"modele":"3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx","personnes":{"Claire":[{"projet":"0F3C2A10-5B6D-4E7F-8A9B-0C1D2E3F4A5B","voix":1,"vecteur":"AACAPwAAAAAAAAAA","date":785930400.25}]},"projets":[{"id":"0F3C2A10-5B6D-4E7F-8A9B-0C1D2E3F4A5B","date":785930400.25,"voix":[{"numero":1,"vecteur":"AACAPwAAAAAAAAAA","plages":[[1200,4200],[9000,12000]],"initiale":"Intervenant 2","sure":false},{"numero":0,"vecteur":"AAAAAAAAgD8AAAAA","plages":[[0,1000]],"sure":true}]}]}"#;

    #[test]
    fn the_file_of_the_mac_is_read_and_written_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, MAC_FILE).unwrap();
        let store = Store::load(&path, MODEL).unwrap();
        assert_eq!(store.known(), known(&[("Claire", &[&CLAIRE])]));
        let voices = &store.projects[0].voices;
        assert_eq!(voices[0].initial.as_deref(), Some("Intervenant 2"));
        assert_eq!(voices[1].vector, MARC);
        assert_eq!((voices[1].initial.as_deref(), voices[1].sure), (None, true));

        store.save(&path).unwrap();
        let original: Value = serde_json::from_str(MAC_FILE).unwrap();
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written, original);
        assert_eq!(Store::load(&path, MODEL).unwrap(), store);
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [FILE_NAME], "no temporary file is left");
    }

    #[test]
    fn a_date_is_seconds_since_2001() {
        let date = Utc.with_ymd_and_hms(2001, 1, 1, 0, 0, 30).unwrap();
        assert_eq!(apple_seconds(date), 30.0);
        let written = serde_json::to_value(noted(Uuid::nil())).unwrap();
        assert_eq!(written["projets"][0]["date"], json!(apple_seconds(now())));
        assert_eq!(
            written["projets"][0]["id"],
            "00000000-0000-0000-0000-000000000000"
        );
    }

    #[test]
    fn no_file_is_an_empty_memory_and_a_change_creates_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bibliotheque").join(FILE_NAME);
        assert_eq!(Store::load(&path, MODEL).unwrap(), Store::new(MODEL));
        // No change: nothing is written.
        modify(&path, MODEL, |_| {}).unwrap();
        assert!(!path.exists());

        let project = Uuid::new_v4();
        let after = modify(&path, MODEL, |store| {
            store.note(
                project,
                vec![voice(0, &CLAIRE, 0, Some("Intervenant 1"), false)],
                now(),
            );
            store.synchronize(project, &[segment(0, 1000, Some("Claire"))], now());
        })
        .unwrap();
        assert_eq!(Store::load(&path, MODEL).unwrap(), after);
        assert_eq!(after.known(), known(&[("Claire", &[&CLAIRE])]));
        let forgotten = modify(&path, MODEL, |store| store.forget("Claire")).unwrap();
        assert!(forgotten.people.is_empty());
        assert!(Store::load(&path, MODEL).unwrap().people.is_empty());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_and_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        for broken in [
            "{",
            "{}",
            r#"{"modele":"m","personnes":{},"projets":[{"id":"x"}]}"#,
        ] {
            fs::write(&path, broken).unwrap();
            let error = Store::load(&path, MODEL).unwrap_err();
            assert!(matches!(error, VoiceprintError::Decode { .. }), "{error}");
            assert!(error.to_string().contains(FILE_NAME), "{error}");
            let changed = modify(&path, MODEL, |store| store.forget("Claire"));
            assert!(changed.is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }
        // A folder in place of the file: an error too, not an empty memory.
        let folder = dir.path().join("dossier");
        fs::create_dir(&folder).unwrap();
        assert!(matches!(
            Store::load(&folder, MODEL),
            Err(VoiceprintError::Read { .. })
        ));
    }

    #[test]
    fn the_vectors_of_another_model_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, MAC_FILE).unwrap();
        let store = Store::load(&path, "another.onnx").unwrap();
        assert_eq!(store, Store::new("another.onnx"));
        // Reading alone writes nothing.
        assert_eq!(fs::read_to_string(&path).unwrap(), MAC_FILE);
    }
}
