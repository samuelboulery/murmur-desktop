//! "Qui parlait ?": what is made of the turns and of the voice vectors that
//! the `murmur-voix` helper gives for the track of the others. Ported from
//! Locuteurs.swift, with the parts of Empreintes.swift that work on turns.
//!
//! Everything is in milliseconds from the start of the track, as in the
//! library. The "Moi" track is one person: none of this is ever called on it.
//!
//! [`plan_units`] is the one rule here that the Mac does not have: see there.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::actions::SPEAKER_PREFIX;
use crate::library::{DetailedSegment, Segment};

/// A voice as a vector: close vectors are one person.
pub type Embedding = Vec<f32>;

/// A stretch of a track, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: i64,
    pub end: i64,
}

impl Span {
    pub fn new(start: i64, end: i64) -> Self {
        Self { start, end }
    }
}

/// A turn as the helper writes it: seconds, and the voice as the helper
/// numbered it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ToolTurn {
    pub start: f64,
    pub end: f64,
    pub speaker: i64,
}

/// A turn of speech, in milliseconds (`Locuteurs.Tour`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub start: i64,
    pub end: i64,
    pub speaker: i64,
}

impl Turn {
    pub fn new(start: i64, end: i64, speaker: i64) -> Self {
        Self {
            start,
            end,
            speaker,
        }
    }
}

/// Similarity above which two voices of the helper are one person
/// (`seuilFusion`, Locuteurs.swift).
pub const MERGE_THRESHOLD: f32 = 0.75;
/// Speech under which a voice is not a person of its own (`plancher`,
/// Locuteurs.swift). In a short file, a twentieth of the speech instead.
pub const FLOOR_MS: i64 = 20_000;
/// Turns one turn may cover; beyond, it is not a turn of speech
/// (`recouvrementMax`, Locuteurs.swift).
pub const MAX_COVERED: usize = 20;
/// Words in a row a voice must say to get its own segment (`suiteMin`,
/// Locuteurs.swift).
pub const MIN_RUN_WORDS: usize = 3;
/// Sound taken per voice for its vector, longest turns first (`extrait`,
/// Empreintes.swift).
pub const SAMPLE_MS: i64 = 30_000;
/// Under this much sound a voice has no vector (`minimum`, Empreintes.swift).
pub const MIN_SAMPLE_MS: i64 = 3_000;

/// Frame of [`plan_units`]: the voice is decided, and the energy given, every
/// 100 ms. Not from the Mac, like the four constants below: the plan of the
/// Tauri app sets them, no recording has tuned them yet.
pub const STEP_MS: i64 = 100;
/// A run of one voice shorter than this is absorbed by its neighbour.
pub const MIN_RUN_MS: i64 = 1_200;
/// How far a cut may move to reach the quietest frame.
pub const SNAP_MS: i64 = 300;
/// A unit shorter than this joins its neighbour.
pub const MIN_UNIT_MS: i64 = 400;
/// No unit is longer than this.
pub const MAX_UNIT_MS: i64 = 30_000;

/// The helper's turns in milliseconds, sorted by start; a turn that does not
/// end after it starts is dropped (`lire`, Locuteurs.swift).
pub fn turns_from_tool(raw: &[ToolTurn]) -> Vec<Turn> {
    let mut turns: Vec<Turn> = raw
        .iter()
        .filter(|t| t.start.is_finite() && t.end.is_finite() && t.end > t.start)
        .map(|t| {
            Turn::new(
                (t.start * 1000.0).round() as i64,
                (t.end * 1000.0).round() as i64,
                t.speaker,
            )
        })
        .collect();
    turns.sort_by_key(|t| t.start);
    turns
}

/// The turns without those that cover more than [`MAX_COVERED`] others: the
/// helper sometimes gives one "turn" from the start of the file to its end,
/// which would win every segment (`sains`, Locuteurs.swift).
pub fn sound_turns(turns: &[Turn]) -> Vec<Turn> {
    let mut starts: Vec<i64> = turns.iter().map(|t| t.start).collect();
    starts.sort_unstable();
    let before = |x: i64| starts.partition_point(|&start| start < x);
    turns
        .iter()
        .filter(|t| before(t.end).saturating_sub(before(t.start + 1)) <= MAX_COVERED)
        .copied()
        .collect()
}

/// What to listen to for the vector of each voice: its longest turns, up to
/// [`SAMPLE_MS`], in time order. A voice that does not reach
/// [`MIN_SAMPLE_MS`] has no entry, so no vector (`plages`, Empreintes.swift).
/// The helper puts the ranges of one voice end to end and gives one vector.
pub fn embedding_ranges(turns: &[Turn]) -> BTreeMap<i64, Vec<Span>> {
    let mut by_voice: BTreeMap<i64, Vec<Turn>> = BTreeMap::new();
    for turn in turns {
        by_voice.entry(turn.speaker).or_default().push(*turn);
    }
    let mut ranges = BTreeMap::new();
    for (voice, mut theirs) in by_voice {
        theirs.sort_by_key(|t| (Reverse(t.end - t.start), t.start));
        let mut left = SAMPLE_MS;
        let mut taken = Vec::new();
        for turn in theirs {
            if left <= 0 {
                break;
            }
            let length = (turn.end - turn.start).min(left);
            taken.push(Span::new(turn.start, turn.start + length));
            left -= length;
        }
        if SAMPLE_MS - left >= MIN_SAMPLE_MS {
            taken.sort_by_key(|span| span.start);
            ranges.insert(voice, taken);
        }
    }
    ranges
}

/// Cosine of two vectors; 0 for different sizes, an empty or a null vector
/// (`similarite`, Empreintes.swift), and for values that are not numbers.
pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut norm_a, mut norm_b) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let cosine = dot / (norm_a * norm_b).sqrt();
    if norm_a > 0.0 && norm_b > 0.0 && cosine.is_finite() {
        cosine
    } else {
        0.0
    }
}

pub(crate) fn voice_count(turns: &[Turn]) -> usize {
    turns
        .iter()
        .map(|t| t.speaker)
        .collect::<BTreeSet<_>>()
        .len()
}

/// Joins the voices that the helper has split: it groups the noisy vectors
/// of short turns and gives dozens of voices for two people, where the
/// vector of a whole voice is clean. From the longest voice to the shortest:
/// each joins the kept voice it is closest to, if it is close
/// ([`MERGE_THRESHOLD`]) or says too little to be a person
/// (`min(FLOOR_MS, total / 20)`); otherwise it is kept. A voice with no
/// vector follows the kept voice nearest in time (`fusionner`,
/// Locuteurs.swift).
///
/// `vectors`: one per voice, over [`embedding_ranges`]. The vector of a
/// voice that has no range there is ignored: the Mac has none for it.
pub fn merge_voices(turns: &[Turn], vectors: &BTreeMap<i64, Embedding>) -> Vec<Turn> {
    let ranges = embedding_ranges(turns);
    let mut time: BTreeMap<i64, i64> = BTreeMap::new();
    for turn in turns {
        *time.entry(turn.speaker).or_insert(0) += turn.end - turn.start;
    }
    let short = FLOOR_MS.min(time.values().sum::<i64>() / 20);
    let mut longest_first: Vec<(i64, i64)> = time.into_iter().collect();
    longest_first.sort_by_key(|&(voice, spoken)| (Reverse(spoken), voice));

    let mut towards: BTreeMap<i64, i64> = BTreeMap::new();
    let mut kept: Vec<(i64, &Embedding)> = Vec::new();
    for (voice, spoken) in longest_first {
        let Some(vector) = vectors.get(&voice).filter(|_| ranges.contains_key(&voice)) else {
            continue;
        };
        // The closest kept voice; between two as close, the smaller number.
        let mut closest: Option<(i64, f32)> = None;
        for &(other, theirs) in &kept {
            let score = similarity(vector, theirs);
            if closest.is_none_or(|(best, top)| score > top || (score == top && other < best)) {
                closest = Some((other, score));
            }
        }
        match closest {
            Some((other, score)) if score >= MERGE_THRESHOLD || spoken < short => {
                towards.insert(voice, other);
            }
            _ => kept.push((voice, vector)),
        }
    }

    let is_kept = |voice: i64| kept.iter().any(|&(k, _)| k == voice);
    let placed: Vec<Turn> = turns
        .iter()
        .map(|t| {
            Turn::new(
                t.start,
                t.end,
                *towards.get(&t.speaker).unwrap_or(&t.speaker),
            )
        })
        .collect();
    let sure: Vec<Turn> = placed
        .iter()
        .filter(|t| is_kept(t.speaker))
        .copied()
        .collect();
    if sure.is_empty() {
        return turns.to_vec();
    }
    let gap = |a: &Turn, b: &Turn| (a.start - b.end).max(b.start - a.end).max(0);
    placed
        .iter()
        .map(|turn| {
            if is_kept(turn.speaker) {
                return *turn;
            }
            match sure.iter().min_by_key(|near| gap(near, turn)) {
                Some(near) => Turn::new(turn.start, turn.end, near.speaker),
                None => *turn,
            }
        })
        .collect()
}

/// Rank of each voice: the one that speaks longest is 1; between two that
/// speak as long, the first heard. Numbered by first appearance, a "oui" or
/// a noise taken for a voice went first, and the main speaker of an hour of
/// meeting was "Intervenant 4" (`rangs`, Locuteurs.swift).
pub fn ranks(turns: &[Turn]) -> BTreeMap<i64, usize> {
    // Voice and time spoken, in the order first heard.
    let mut heard: Vec<(i64, i64)> = Vec::new();
    for turn in turns {
        let length = turn.end - turn.start;
        match heard.iter_mut().find(|(voice, _)| *voice == turn.speaker) {
            Some((_, spoken)) => *spoken += length,
            None => heard.push((turn.speaker, length)),
        }
    }
    let mut sorted: Vec<(usize, (i64, i64))> = heard.into_iter().enumerate().collect();
    sorted.sort_by_key(|&(order, (_, spoken))| (Reverse(spoken), order));
    sorted
        .into_iter()
        .enumerate()
        .map(|(rank, (_, (voice, _)))| (voice, rank + 1))
        .collect()
}

/// Name that [`names`] sets on each voice: "Intervenant n" by time spoken,
/// or `alone` for a single voice, which has no label without it
/// (`etiquettes`, Empreintes.swift).
pub fn labels(turns: &[Turn], alone: Option<&str>) -> BTreeMap<i64, String> {
    let rank = ranks(turns);
    if rank.len() == 1 {
        return rank
            .keys()
            .filter_map(|&voice| alone.map(|name| (voice, name.to_string())))
            .collect();
    }
    rank.into_iter()
        .map(|(voice, rank)| (voice, format!("{SPEAKER_PREFIX} {rank}")))
        .collect()
}

/// Time each voice speaks between `start` and `end`.
fn talk_time(turns: &[Turn], start: i64, end: i64) -> BTreeMap<i64, i64> {
    let mut time = BTreeMap::new();
    for turn in turns {
        let common = end.min(turn.end) - start.max(turn.start);
        if common > 0 {
            *time.entry(turn.speaker).or_insert(0) += common;
        }
    }
    time
}

/// The voice that speaks most between `start` and `end`; between two that
/// speak as much, the smaller number (`decouper`, Locuteurs.swift).
fn main_voice(turns: &[Turn], start: i64, end: i64) -> Option<i64> {
    talk_time(turns, start, end)
        .into_iter()
        .map(|(voice, spoken)| (spoken, Reverse(voice)))
        .max()
        .map(|(_, Reverse(voice))| voice)
}

/// Voice name of each segment of the track: the voice that speaks longest
/// during it, numbered by time spoken ([`ranks`]); between two, the one of
/// smaller rank. `None` when nobody speaks during the segment: it keeps the
/// label of its track.
///
/// A single voice in all: `alone` everywhere (the only guest of the
/// meeting, otherwise the label of the track, so that renaming it names the
/// person in one gesture); `None` without `alone`, or without any turn
/// (`noms`, Locuteurs.swift).
pub fn names(segments: &[Span], turns: &[Turn], alone: Option<&str>) -> Vec<Option<String>> {
    if voice_count(turns) <= 1 {
        let name = alone.filter(|_| !turns.is_empty()).map(str::to_string);
        return segments.iter().map(|_| name.clone()).collect();
    }
    let rank = ranks(turns);
    segments
        .iter()
        .map(|segment| {
            talk_time(turns, segment.start, segment.end)
                .into_iter()
                .filter_map(|(voice, spoken)| rank.get(&voice).map(|&r| (spoken, Reverse(r))))
                .max()
                .map(|(_, Reverse(rank))| format!("{SPEAKER_PREFIX} {rank}"))
        })
        .collect()
}

/// A voice still numbered in a transcription, to be named: the time it
/// speaks and the start of its longest segment, to listen to it
/// (`VoixANommer`, Locuteurs.swift).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoiceToName {
    pub name: String,
    pub duration: i64,
    pub excerpt: i64,
}

/// The voices still numbered ("Intervenant n") of the segments, the one
/// that speaks most first (`aNommer`, Locuteurs.swift).
pub fn voices_to_name(segments: &[Segment]) -> Vec<VoiceToName> {
    // Name: time spoken, length of the longest segment, its start.
    let mut voices: BTreeMap<&str, (i64, i64, i64)> = BTreeMap::new();
    for segment in segments {
        let Some(name) = segment.speaker.as_deref() else {
            continue;
        };
        let numbered = name
            .strip_prefix(SPEAKER_PREFIX)
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|number| number.parse::<i64>().is_ok());
        if !numbered {
            continue;
        }
        let length = segment.end - segment.start;
        let voice = voices.entry(name).or_insert((0, -1, 0));
        voice.0 += length;
        if length > voice.1 {
            (voice.1, voice.2) = (length, segment.start);
        }
    }
    let mut found: Vec<VoiceToName> = voices
        .into_iter()
        .map(|(name, (duration, _, excerpt))| VoiceToName {
            name: name.to_string(),
            duration,
            excerpt,
        })
        .collect();
    // Already in name order; the sort is stable.
    found.sort_by_key(|voice| Reverse(voice.duration));
    found
}

/// Runs of one voice among `voices`, as (first, last, voice). A gap takes
/// the voice before it, a leading gap the voice after. A run shorter than
/// `min` joins the one before it, the first run the one after
/// (`decouper`, Locuteurs.swift).
fn smoothed_runs(voices: &[Option<i64>], min: usize) -> Vec<(usize, usize, Option<i64>)> {
    let mut filled = voices.to_vec();
    for i in 1..filled.len() {
        if filled[i].is_none() {
            filled[i] = filled[i - 1];
        }
    }
    for i in (0..filled.len().saturating_sub(1)).rev() {
        if filled[i].is_none() {
            filled[i] = filled[i + 1];
        }
    }
    let mut runs: Vec<(usize, usize, Option<i64>)> = Vec::new();
    for (i, voice) in filled.into_iter().enumerate() {
        match runs.last_mut() {
            Some(last) if last.2 == voice => last.1 = i,
            _ => runs.push((i, i, voice)),
        }
    }
    let mut smooth: Vec<(usize, usize, Option<i64>)> = Vec::new();
    for run in runs {
        match smooth.last_mut() {
            Some(last) if run.1 - run.0 + 1 < min || last.2 == run.2 => last.1 = run.1,
            _ => smooth.push(run),
        }
    }
    if smooth.len() > 1 && smooth[0].1 - smooth[0].0 + 1 < min {
        smooth[1].0 = smooth[0].0;
        smooth.remove(0);
    }
    smooth
}

/// Cuts a segment where the voice changes, for an engine that dates words.
/// Each word takes the voice that speaks most during it. A segment of fewer
/// than twice [`MIN_RUN_WORDS`] words, or whose text is not its words put
/// end to end, stays whole, and so does every segment when there is a
/// single voice (`decouper`, Locuteurs.swift).
pub fn split_segments(segments: Vec<DetailedSegment>, turns: &[Turn]) -> Vec<DetailedSegment> {
    if voice_count(turns) <= 1 {
        return segments;
    }
    let said = |words: &[crate::library::Word]| {
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        texts.join(" ")
    };
    let mut cut = Vec::with_capacity(segments.len());
    for detailed in segments {
        if detailed.words.len() < 2 * MIN_RUN_WORDS
            || said(&detailed.words) != detailed.segment.text
        {
            cut.push(detailed);
            continue;
        }
        let voices: Vec<Option<i64>> = detailed
            .words
            .iter()
            .map(|word| main_voice(turns, word.start, word.end + 1))
            .collect();
        let runs = smoothed_runs(&voices, MIN_RUN_WORDS);
        if runs.len() < 2 {
            cut.push(detailed);
            continue;
        }
        let last = runs.len() - 1;
        for (rank, &(first, end, _)) in runs.iter().enumerate() {
            let words = detailed.words[first..=end].to_vec();
            let mut segment = detailed.segment.with_text(said(&words));
            if rank > 0 {
                segment.start = detailed.words[first].start;
            }
            if rank < last {
                segment.end = detailed.words[end].end;
            }
            cut.push(DetailedSegment { segment, words });
        }
    }
    cut
}

/// What a recording is cut into before it is transcribed.
pub type Unit = Span;

/// Level of each [`STEP_MS`] frame of a recording (root mean square), the
/// curve [`plan_units`] reads.
pub fn energy_curve(samples: &[f32], sample_rate: usize) -> Vec<f32> {
    let frame = (sample_rate * STEP_MS as usize / 1000).max(1);
    samples
        .chunks(frame)
        .map(|chunk| (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt())
        .collect()
}

/// Middle of the quietest frame within [`SNAP_MS`] of `cut`, strictly
/// between `floor` and `ceiling`; between two as quiet, the nearest. `cut`
/// itself when the curve has no such frame.
fn quietest(energy: &[f32], cut: i64, floor: i64, ceiling: i64) -> i64 {
    let first = ((cut - SNAP_MS).max(0) / STEP_MS) as usize;
    let last = ((cut + SNAP_MS).max(0) / STEP_MS) as usize;
    energy
        .iter()
        .enumerate()
        .skip(first)
        .take_while(|(frame, _)| *frame <= last)
        .map(|(frame, &level)| (level, frame as i64 * STEP_MS + STEP_MS / 2))
        .filter(|&(level, middle)| {
            level.is_finite()
                && (middle - cut).abs() <= SNAP_MS
                && floor < middle
                && middle < ceiling
        })
        .min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then((a.1 - cut).abs().cmp(&(b.1 - cut).abs()))
        })
        .map_or(cut, |(_, middle)| middle)
}

/// The pieces between `bounds`; one shorter than [`MIN_UNIT_MS`] joins the
/// piece before it, the first piece the one after.
fn join_short(bounds: &[i64]) -> Vec<Span> {
    let mut pieces: Vec<Span> = Vec::new();
    for pair in bounds.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if end <= start {
            continue;
        }
        match pieces.last_mut() {
            Some(last) if end - start < MIN_UNIT_MS || last.end - last.start < MIN_UNIT_MS => {
                last.end = end
            }
            _ => pieces.push(Span::new(start, end)),
        }
    }
    pieces
}

/// Where to cut the speech of the track of the others before it is
/// transcribed, so that each unit is one voice.
///
/// Not from the Mac: there, the engine dates each word and a segment is cut
/// between two words ([`split_segments`]). The engine of this app dates
/// spans only, so the cut is made before transcription, by the rules of the
/// plan of the Tauri app:
///
/// - The voice detector stays the source of the speech (`vad_spans`): the
///   units cover exactly those spans. The turns, joined by
///   [`merge_voices`], only say where to cut inside a span.
/// - Every [`STEP_MS`] takes the voice that speaks most during it. A run of
///   one voice shorter than [`MIN_RUN_MS`] is absorbed by its neighbour, as
///   the Mac does with runs of fewer than three words.
/// - Each cut moves to the middle of the quietest frame within
///   [`SNAP_MS`]. `energy` is the level of each [`STEP_MS`] frame from the
///   start of the track ([`energy_curve`]); without it the cuts stay put.
/// - A unit shorter than [`MIN_UNIT_MS`] joins its neighbour, and one
///   longer than [`MAX_UNIT_MS`] is split evenly, at quiet frames.
///
/// With one voice or none, nothing is cut but the units too long. Each
/// transcribed unit then gets its voice from [`names`], like any segment.
pub fn plan_units(vad_spans: &[Span], turns: &[Turn], energy: &[f32]) -> Vec<Unit> {
    let several = voice_count(turns) > 1;
    let min_run = (MIN_RUN_MS / STEP_MS) as usize;
    let mut units = Vec::new();
    for span in vad_spans.iter().filter(|span| span.end > span.start) {
        let mut bounds = vec![span.start];
        if several {
            // ponytail: every step looks at every turn of the span; an
            // index of the turns by time if a long span ever shows up slow.
            let inside: Vec<Turn> = turns
                .iter()
                .filter(|t| t.end > span.start && t.start < span.end)
                .copied()
                .collect();
            let steps = (span.end - span.start + STEP_MS - 1) / STEP_MS;
            let voices: Vec<Option<i64>> = (0..steps)
                .map(|step| {
                    let from = span.start + step * STEP_MS;
                    main_voice(&inside, from, (from + STEP_MS).min(span.end))
                })
                .collect();
            for &(first, _, _) in smoothed_runs(&voices, min_run).iter().skip(1) {
                let floor = bounds.last().copied().unwrap_or(span.start);
                let change = span.start + first as i64 * STEP_MS;
                bounds.push(quietest(energy, change, floor, span.end));
            }
        }
        bounds.push(span.end);
        for piece in join_short(&bounds) {
            // Room for a cut to move both ways without passing the limit.
            let length = piece.end - piece.start;
            let room = MAX_UNIT_MS - 2 * SNAP_MS;
            let parts = if length > MAX_UNIT_MS {
                (length + room - 1) / room
            } else {
                1
            };
            let mut start = piece.start;
            for part in 1..parts {
                let cut = quietest(
                    energy,
                    piece.start + length * part / parts,
                    start,
                    piece.end,
                );
                units.push(Span::new(start, cut));
                start = cut;
            }
            units.push(Span::new(start, piece.end));
        }
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Word;

    fn seconds(start: i64, end: i64, speaker: i64) -> Turn {
        Turn::new(start * 1000, end * 1000, speaker)
    }

    fn numbered(rank: usize) -> Option<String> {
        Some(format!("{SPEAKER_PREFIX} {rank}"))
    }

    fn speakers(turns: &[Turn]) -> Vec<i64> {
        turns.iter().map(|t| t.speaker).collect()
    }

    /// The turns of `Locuteurs.verifier`, as the helper gives them.
    #[allow(clippy::approx_constant)] // 0.318 s is the Mac's case, not 1/pi.
    fn three_turns() -> Vec<Turn> {
        turns_from_tool(&[
            ToolTurn {
                start: 4.1,
                end: 6.0,
                speaker: 0,
            },
            ToolTurn {
                start: 0.318,
                end: 3.9,
                speaker: 1,
            },
            ToolTurn {
                start: 5.5,
                end: 9.25,
                speaker: 1,
            },
        ])
    }

    #[test]
    fn tool_turns_become_sorted_milliseconds() {
        assert_eq!(
            three_turns(),
            [
                Turn::new(318, 3900, 1),
                Turn::new(4100, 6000, 0),
                Turn::new(5500, 9250, 1)
            ]
        );
        let raw = |start: f64, end: f64| ToolTurn {
            start,
            end,
            speaker: 0,
        };
        assert!(turns_from_tool(&[raw(1.0, 0.5), raw(2.0, 2.0), raw(f64::NAN, 2.0)]).is_empty());
    }

    #[test]
    fn a_segment_takes_the_voice_that_speaks_longest_during_it() {
        // Voice 1 speaks most: it is "Intervenant 1" whatever its number.
        let spans = [
            Span::new(0, 3000),
            Span::new(4200, 5800),
            Span::new(5600, 9000),
            Span::new(9500, 9800),
        ];
        assert_eq!(
            names(&spans, &three_turns(), None),
            [numbered(1), numbered(2), numbered(1), None]
        );
    }

    #[test]
    fn a_turn_that_covers_dozens_of_others_is_dropped() {
        let tight: Vec<Turn> = (0..40)
            .map(|i| Turn::new(i * 1000, i * 1000 + 800, i % 3))
            .collect();
        let mut with_fake = tight.clone();
        with_fake.push(Turn::new(500, 39_500, 9));
        assert_eq!(sound_turns(&with_fake), tight);
        assert_eq!(sound_turns(&tight), tight);
        assert!(sound_turns(&[]).is_empty());
        // A long ordinary turn stays.
        let long = [Turn::new(0, 30_000, 0), Turn::new(10_000, 12_000, 1)];
        assert_eq!(sound_turns(&long).len(), 2);
    }

    #[test]
    fn rank_follows_time_spoken_not_first_appearance() {
        let brief = [
            Turn::new(0, 400, 7),
            Turn::new(500, 9000, 2),
            Turn::new(9000, 9400, 7),
        ];
        assert_eq!(ranks(&brief), BTreeMap::from([(2, 1), (7, 2)]));
        assert_eq!(
            names(&[Span::new(0, 400), Span::new(500, 9000)], &brief, None),
            [numbered(2), numbered(1)]
        );
    }

    #[test]
    fn a_single_voice_takes_the_given_name_or_none() {
        let one = [Turn::new(0, 2000, 3)];
        assert_eq!(names(&[Span::new(0, 1000)], &one, None), [None]);
        assert_eq!(
            names(
                &[Span::new(0, 1000), Span::new(3000, 4000)],
                &one,
                Some("Claire")
            ),
            [Some("Claire".to_string()), Some("Claire".to_string())]
        );
        assert_eq!(names(&[Span::new(0, 1000)], &[], Some("Claire")), [None]);
    }

    #[test]
    fn between_two_voices_as_long_the_first_heard_wins() {
        let even = [Turn::new(0, 500, 0), Turn::new(500, 1000, 1)];
        assert_eq!(names(&[Span::new(0, 1000)], &even, None), [numbered(1)]);
    }

    #[test]
    fn labels_are_those_of_names() {
        let two = [Turn::new(0, 1000, 4), Turn::new(1000, 2000, 1)];
        let placed = labels(&two, None);
        assert_eq!(placed[&4], "Intervenant 1");
        assert_eq!(placed[&1], "Intervenant 2");
        assert_eq!(
            names(&[Span::new(0, 1000), Span::new(1000, 2000)], &two, None),
            [Some(placed[&4].clone()), Some(placed[&1].clone())]
        );
        assert_eq!(
            labels(&two[..1], Some("Autres")),
            BTreeMap::from([(4, "Autres".to_string())])
        );
        assert!(labels(&two[..1], None).is_empty());
        assert!(labels(&[], None).is_empty());
    }

    #[test]
    fn voices_split_by_the_helper_are_joined() {
        // 630 s of speech: 0 and 1 speak long and are not alike; 2 is like
        // 0; 3 is like nobody but speaks 9 s; 4 has no vector and touches a
        // turn of 1; 5 is like nobody and speaks 30 s: a third person.
        let cut = [
            seconds(0, 300, 0),
            seconds(300, 500, 1),
            seconds(500, 560, 2),
            seconds(560, 569, 3),
            seconds(571, 572, 4),
            seconds(572, 600, 1),
            seconds(600, 630, 5),
        ];
        let vectors = BTreeMap::from([
            (0, vec![1.0, 0.0, 0.0]),
            (1, vec![0.0, 1.0, 0.0]),
            (2, vec![0.9, 0.1, 0.0]),
            (3, vec![0.6, 0.5, 0.3]),
            (5, vec![0.0, 0.0, 1.0]),
        ]);
        assert_eq!(
            speakers(&merge_voices(&cut, &vectors)),
            [0, 1, 0, 0, 1, 1, 5]
        );
        assert_eq!(merge_voices(&cut, &BTreeMap::new()), cut);
        // A vector the Mac would not have (1 s of voice) changes nothing.
        let mut with_extra = vectors.clone();
        with_extra.insert(4, vec![0.0, 0.0, 1.0]);
        assert_eq!(
            speakers(&merge_voices(&cut, &with_extra)),
            [0, 1, 0, 0, 1, 1, 5]
        );
    }

    #[test]
    fn two_short_voices_of_a_short_file_stay_two() {
        let short = [seconds(0, 13, 0), seconds(13, 26, 1)];
        let vectors = BTreeMap::from([(0, vec![1.0, 0.0]), (1, vec![0.0, 1.0])]);
        assert_eq!(merge_voices(&short, &vectors), short);
    }

    #[test]
    fn cosine_of_two_vectors() {
        assert!((similarity(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert_eq!(similarity(&[1.0, 0.0], &[0.0, 1.0]), 0.0);
        assert_eq!(similarity(&[1.0], &[1.0, 2.0]), 0.0);
        assert_eq!(similarity(&[0.0, 0.0], &[1.0, 1.0]), 0.0);
        assert_eq!(similarity(&[f32::NAN, 1.0], &[1.0, 1.0]), 0.0);
    }

    #[test]
    fn ranges_take_the_longest_turns_of_each_voice() {
        // Voice 0: 2 s and 2.5 s; voice 1: 1 s, too short; voice 2: 40 s,
        // bounded to 30.
        let turns = [
            Turn::new(0, 2000, 0),
            Turn::new(2000, 3000, 1),
            Turn::new(3000, 5500, 0),
            Turn::new(6000, 46_000, 2),
        ];
        assert_eq!(
            embedding_ranges(&turns),
            BTreeMap::from([
                (0, vec![Span::new(0, 2000), Span::new(3000, 5500)]),
                (2, vec![Span::new(6000, 36_000)]),
            ])
        );
    }

    fn said(texts: &[&str], start: i64, end: i64) -> Segment {
        Segment::new(texts.join(" "), start, end)
    }

    fn ten_words() -> Vec<Word> {
        (0..10)
            .map(|i| Word {
                text: format!("m{i}"),
                start: i * 1000,
                end: i * 1000 + 900,
            })
            .collect()
    }

    #[test]
    fn a_segment_is_cut_where_the_voice_changes() {
        let words = ten_words();
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        let mut segment = said(&texts, 0, 10_000);
        segment.favorite = true;
        let whole = DetailedSegment {
            segment,
            words: words.clone(),
        };
        let two = [Turn::new(0, 5000, 0), Turn::new(5000, 10_000, 1)];
        let cut = split_segments(vec![whole.clone()], &two);
        assert_eq!(cut.len(), 2);
        assert_eq!(cut[0].segment.text, "m0 m1 m2 m3 m4");
        assert_eq!(cut[1].segment.text, "m5 m6 m7 m8 m9");
        assert_eq!((cut[0].segment.start, cut[0].segment.end), (0, 4900));
        assert_eq!((cut[1].segment.start, cut[1].segment.end), (5000, 10_000));
        assert!(cut.iter().all(|d| d.segment.favorite));
        assert_eq!(cut[1].words, words[5..]);

        // A lone word of another voice, a single voice, a text that is not
        // its words: the segment stays whole.
        let one_word = [
            Turn::new(0, 4000, 0),
            Turn::new(4000, 5000, 1),
            Turn::new(5000, 10_000, 0),
        ];
        assert_eq!(
            split_segments(vec![whole.clone()], &one_word),
            std::slice::from_ref(&whole)
        );
        assert_eq!(
            split_segments(vec![whole.clone()], &two[..1]),
            std::slice::from_ref(&whole)
        );
        let edited = DetailedSegment {
            segment: Segment::new("Autre texte", 0, 10_000),
            words,
        };
        assert_eq!(split_segments(vec![edited.clone()], &two), [edited]);
        assert!(split_segments(vec![], &two).is_empty());
    }

    #[test]
    fn numbered_voices_are_listed_to_be_named() {
        let segment = |text: &str, start: i64, end: i64, speaker: Option<&str>| {
            let mut segment = Segment::new(text, start, end);
            segment.speaker = speaker.map(str::to_string);
            segment
        };
        let segments = [
            segment("a", 0, 1000, Some("Intervenant 2")),
            segment("b", 1000, 5000, Some("Intervenant 1")),
            segment("c", 5000, 6000, Some("Claire")),
            segment("d", 6000, 8000, Some("Intervenant 2")),
            segment("e", 8000, 9000, None),
            segment("f", 9000, 9500, Some("Intervenant du jour")),
        ];
        let voice = |name: &str, duration: i64, excerpt: i64| VoiceToName {
            name: name.to_string(),
            duration,
            excerpt,
        };
        assert_eq!(
            voices_to_name(&segments),
            [
                voice("Intervenant 1", 4000, 1000),
                voice("Intervenant 2", 3000, 6000)
            ]
        );
        assert!(voices_to_name(&[segments[2].clone(), segments[4].clone()]).is_empty());
    }

    /// A flat curve of `frames` frames, quiet at `quiet`.
    fn curve(frames: usize, quiet: &[usize]) -> Vec<f32> {
        (0..frames)
            .map(|frame| if quiet.contains(&frame) { 0.01 } else { 0.5 })
            .collect()
    }

    #[test]
    fn one_voice_or_none_is_not_cut() {
        let spans = [Span::new(200, 4000), Span::new(6000, 9000)];
        assert_eq!(plan_units(&spans, &[], &curve(100, &[30])), spans);
        let one = [Turn::new(0, 9000, 3)];
        assert_eq!(plan_units(&spans, &one, &curve(100, &[30])), spans);
        assert!(plan_units(&[Span::new(500, 500)], &one, &[]).is_empty());
    }

    #[test]
    fn a_span_is_cut_at_the_quietest_frame_near_the_change_of_voice() {
        let span = [Span::new(0, 10_000)];
        let turns = [Turn::new(0, 5000, 0), Turn::new(5000, 10_000, 1)];
        // The voice changes at 5000; the pause is the frame 5200 to 5300.
        let units = plan_units(&span, &turns, &curve(100, &[52]));
        assert_eq!(units, [Span::new(0, 5250), Span::new(5250, 10_000)]);
        assert_eq!(
            names(&units, &turns, None),
            [numbered(1), numbered(2)],
            "each unit is one voice"
        );
        // A quieter frame further than 300 ms is not reached.
        assert_eq!(
            plan_units(&span, &turns, &curve(100, &[56]))[0].end,
            4950,
            "flat curve near the change: the frame nearest to it"
        );
        // Without a curve the cut stays where the voice changes.
        assert_eq!(plan_units(&span, &turns, &[])[0].end, 5000);
    }

    #[test]
    fn a_short_run_of_another_voice_is_absorbed() {
        let span = [Span::new(0, 10_000)];
        let interjection = [
            Turn::new(0, 4000, 0),
            Turn::new(4000, 4800, 1),
            Turn::new(4800, 10_000, 0),
        ];
        assert_eq!(plan_units(&span, &interjection, &[]), span);
        // From 1 200 ms on, it is a turn of its own.
        let answer = [
            Turn::new(0, 4000, 0),
            Turn::new(4000, 5200, 1),
            Turn::new(5200, 10_000, 0),
        ];
        assert_eq!(
            plan_units(&span, &answer, &[]),
            [
                Span::new(0, 4000),
                Span::new(4000, 5200),
                Span::new(5200, 10_000)
            ]
        );
        // A short first run joins the next one; a silence between two
        // turns belongs to the voice before it.
        let late = [Turn::new(0, 500, 1), Turn::new(900, 6000, 0)];
        assert_eq!(plan_units(&[Span::new(0, 6000)], &late, &[]).len(), 1);
    }

    #[test]
    fn units_cover_exactly_the_spans_of_the_voice_detector() {
        let spans = [Span::new(300, 7450), Span::new(9000, 21_030)];
        let turns = [
            Turn::new(0, 3000, 0),
            Turn::new(3100, 6900, 1),
            Turn::new(9500, 15_000, 0),
            Turn::new(15_000, 22_000, 2),
        ];
        let units = plan_units(&spans, &turns, &curve(220, &[28, 33, 151]));
        assert_eq!(units.first().map(|u| u.start), Some(300));
        assert_eq!(units.last().map(|u| u.end), Some(21_030));
        for pair in units.windows(2) {
            assert!(pair[0].end == pair[1].start || (pair[0].end, pair[1].start) == (7450, 9000));
        }
        assert!(units.iter().all(|u| u.end - u.start >= MIN_UNIT_MS));
        assert_eq!(units.len(), 4);
    }

    #[test]
    fn a_short_piece_joins_its_neighbour() {
        assert_eq!(
            join_short(&[0, 2000, 2300, 5000]),
            [Span::new(0, 2300), Span::new(2300, 5000)]
        );
        assert_eq!(join_short(&[0, 300, 5000]), [Span::new(0, 5000)]);
        // Speech is never dropped: a short span alone stays.
        assert_eq!(join_short(&[0, 300]), [Span::new(0, 300)]);
        assert_eq!(join_short(&[0, 0, 900]), [Span::new(0, 900)]);
    }

    #[test]
    fn a_long_unit_is_split_evenly_at_quiet_frames() {
        let span = [Span::new(0, 70_000)];
        let even = plan_units(&span, &[], &[]);
        assert_eq!(
            even,
            [
                Span::new(0, 23_333),
                Span::new(23_333, 46_666),
                Span::new(46_666, 70_000)
            ]
        );
        // A pause 200 ms before the first even cut takes it.
        let units = plan_units(&span, &[], &curve(700, &[231]));
        assert_eq!(units[0].end, 23_150);
        assert!(units.iter().all(|u| u.end - u.start <= MAX_UNIT_MS));
        // Thirty seconds are one unit.
        assert_eq!(plan_units(&[Span::new(0, 30_000)], &[], &[]).len(), 1);
        // Just above the limit, a cut that moves does not pass it.
        let pieces = plan_units(&[Span::new(0, 58_700)], &[], &curve(600, &[290, 296]));
        assert!(pieces.iter().all(|u| u.end - u.start <= MAX_UNIT_MS));
    }

    #[test]
    fn the_curve_is_the_level_of_each_frame() {
        let mut samples = vec![0.5f32; 1600];
        samples.extend(vec![0.0f32; 1600]);
        samples.extend(vec![-0.25f32; 800]);
        let levels = energy_curve(&samples, 16_000);
        assert_eq!(levels.len(), 3);
        assert!((levels[0] - 0.5).abs() < 1e-6);
        assert_eq!(levels[1], 0.0);
        assert!((levels[2] - 0.25).abs() < 1e-6);
        assert!(energy_curve(&[], 16_000).is_empty());
    }
}
