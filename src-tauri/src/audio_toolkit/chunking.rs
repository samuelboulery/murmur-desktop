//! Long-form chunking: long audio is decoded in chunks cut at pauses, because
//! most models' accuracy degrades past 30-40 s of audio in one run.
//!
//! Cuts come from per-frame voice activity probabilities. Every duration here
//! is in samples of 16 kHz audio, never in frames, so any detector's frame size
//! works with the same rules. The thresholds are Silero's.
//!
//! Ported from pi-voice's `chunking.ts`. The cut plan is the same; the Rust
//! version returns chunks for the caller to decode rather than decoding them.

use std::ops::Range;

use anyhow::Result;
use log::{debug, warn};
use once_cell::sync::Lazy;
use regex::Regex;

use super::constants;
use super::vad::SpeechScorer;

const RATE: usize = constants::WHISPER_SAMPLE_RATE as usize;

const TARGET_SECONDS: f64 = 30.0;
/// Audio up to this many samples is decoded in one piece; longer audio is cut.
const MAX_CHUNK_SAMPLES: usize = 40 * RATE;
const MIN_CHUNK_SAMPLES: usize = 5 * RATE;
/// Live, a cut is only final once this much audio past its window is scored:
/// then no cut it allows can leave a short rest, so live cuts match the plan
/// for the whole clip.
const LOOKAHEAD_SAMPLES: usize = MIN_CHUNK_SAMPLES;

// Silero's `get_speech_timestamps` defaults, as `VadSession::run` applies them.
const THRESHOLD: f32 = 0.5;
const NEG_THRESHOLD: f32 = THRESHOLD - 0.15;
const MIN_SPEECH_SAMPLES: usize = 250 * RATE / 1000;
const MIN_SILENCE_SAMPLES: usize = 100 * RATE / 1000;
const SPEECH_PAD_SAMPLES: usize = 30 * RATE / 1000;

/// Speech segments, in samples, from per-frame speech probabilities: Silero's
/// `get_speech_timestamps` without a maximum speech length. `samples` is the
/// length of the audio the probabilities score.
fn speech_segments(probs: &[f32], frame_samples: usize, samples: usize) -> Vec<Range<usize>> {
    let mut segments: Vec<Range<usize>> = Vec::new();
    let mut triggered = false;
    let mut start = 0;
    let mut temp_end: Option<usize> = None;
    for (i, &prob) in probs.iter().enumerate() {
        let at = i * frame_samples;
        if prob >= THRESHOLD {
            temp_end = None;
            if !triggered {
                triggered = true;
                start = at;
            }
            continue;
        }
        if prob < NEG_THRESHOLD && triggered {
            let end = *temp_end.get_or_insert(at);
            if at - end < MIN_SILENCE_SAMPLES {
                continue;
            }
            if end - start > MIN_SPEECH_SAMPLES {
                segments.push(start..end);
            }
            triggered = false;
            temp_end = None;
        }
    }
    if triggered && samples.saturating_sub(start) > MIN_SPEECH_SAMPLES {
        segments.push(start..samples);
    }

    for i in 0..segments.len() {
        if i == 0 {
            segments[0].start = segments[0].start.saturating_sub(SPEECH_PAD_SAMPLES);
        }
        if i + 1 == segments.len() {
            segments[i].end = (segments[i].end + SPEECH_PAD_SAMPLES).min(samples);
            continue;
        }
        let silence = segments[i + 1].start - segments[i].end;
        let pad = if silence < 2 * SPEECH_PAD_SAMPLES {
            silence / 2
        } else {
            SPEECH_PAD_SAMPLES
        };
        segments[i].end = (segments[i].end + pad).min(samples);
        segments[i + 1].start = segments[i + 1].start.saturating_sub(pad);
    }
    segments
}

/// A place a chunk may end: the middle of a pause.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CutCandidate {
    cut: usize,
    gap_seconds: f64,
}

/// One candidate in the middle of each pause, lead-in and tail included.
fn cut_candidates(segments: &[Range<usize>], samples: usize) -> Vec<CutCandidate> {
    let mut candidates = Vec::new();
    let mut silence_start = 0;
    for segment in segments
        .iter()
        .cloned()
        .chain(std::iter::once(samples..samples))
    {
        if segment.start > silence_start {
            candidates.push(CutCandidate {
                cut: (silence_start + segment.start) / 2,
                gap_seconds: (segment.start - silence_start) as f64 / RATE as f64,
            });
        }
        silence_start = silence_start.max(segment.end);
    }
    candidates
}

/// Greedy, left to right from `from`: each cut is the best-scoring pause
/// 5-40 s after the previous one, preferring long pauses near 30 s and ones
/// that leave at least 5 s after them. With no pause, it is a hard cut at 40 s,
/// or halfway when that would leave under 5 s. Audio of 40 s or less is never
/// cut. `candidates` must be in order.
fn plan_cuts(candidates: &[CutCandidate], samples: usize, from: usize) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut start = from;
    // Each window starts after the last, so earlier candidates never return.
    let mut first = 0;
    while samples - start > MAX_CHUNK_SAMPLES {
        while first < candidates.len() && candidates[first].cut < start + MIN_CHUNK_SAMPLES {
            first += 1;
        }
        // A pause that leaves under 5 s is only used when no other pause will do.
        let mut best: Option<(usize, f64)> = None;
        let mut fallback: Option<(usize, f64)> = None;
        for candidate in candidates[first..]
            .iter()
            .take_while(|candidate| candidate.cut <= start + MAX_CHUNK_SAMPLES)
        {
            let position = (candidate.cut - start) as f64 / RATE as f64;
            let off_target = if position > TARGET_SECONDS {
                0.1 * (position - TARGET_SECONDS)
            } else {
                0.05 * (TARGET_SECONDS - position)
            };
            let score = candidate.gap_seconds.min(1.0) - off_target;
            if samples - candidate.cut >= MIN_CHUNK_SAMPLES
                && best.is_none_or(|(_, best)| score > best)
            {
                best = Some((candidate.cut, score));
            }
            if fallback.is_none_or(|(_, fallback)| score > fallback) {
                fallback = Some((candidate.cut, score));
            }
        }
        let hard_cut = if samples - start < MAX_CHUNK_SAMPLES + MIN_CHUNK_SAMPLES {
            start + (samples - start) / 2
        } else {
            start + MAX_CHUNK_SAMPLES
        };
        start = best.or(fallback).map_or(hard_cut, |(cut, _)| cut);
        cuts.push(start);
    }
    cuts
}

/// murmur: a dictation is cut at its pauses long before it reaches 40 s, so
/// that only the audio after the last pause is left to decode when the key is
/// released. The price is context: each chunk is punctuated on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EagerCuts {
    /// A chunk is at least this long, in samples.
    pub min_chunk: usize,
    /// Only a pause this long is cut, in samples.
    pub min_gap: usize,
    /// This much speech must follow a pause before it is cut, in samples: a
    /// cut is never followed by silence alone.
    pub min_rest: usize,
}

impl Default for EagerCuts {
    fn default() -> Self {
        Self {
            min_chunk: 3 * RATE,
            min_gap: 400 * RATE / 1000,
            min_rest: RATE,
        }
    }
}

impl EagerCuts {
    /// Calibration knob: `MURMUR_EAGER_CUTS="3,0.4,1"` (seconds: chunk, gap,
    /// rest) turns eager cuts on for whole clips too, which have none by
    /// default, so that a file from the CLI is cut as a dictation would be.
    pub fn from_env() -> Option<Self> {
        Self::parse(&std::env::var("MURMUR_EAGER_CUTS").ok()?)
    }

    fn parse(value: &str) -> Option<Self> {
        let seconds = value
            .split(',')
            .map(|part| part.trim().parse::<f64>().ok().filter(|s| *s >= 0.0))
            .collect::<Option<Vec<_>>>();
        match seconds.as_deref() {
            Some(&[chunk, gap, rest]) => Some(Self {
                min_chunk: (chunk * RATE as f64) as usize,
                min_gap: (gap * RATE as f64) as usize,
                min_rest: (rest * RATE as f64) as usize,
            }),
            _ => {
                warn!(
                    "MURMUR_EAGER_CUTS ignored, expected \"chunk,gap,rest\" in seconds: {value:?}"
                );
                None
            }
        }
    }
}

/// Left to right from `from`: a cut in the middle of every pause between two
/// speech segments that is long enough, ends a long enough chunk and has
/// enough audio after it. Lead-in and trailing silence are never cut off.
fn plan_eager_cuts(
    segments: &[Range<usize>],
    samples: usize,
    from: usize,
    eager: EagerCuts,
) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut start = from;
    for pair in segments.windows(2) {
        let (pause, speech) = (pair[0].end, pair[1].start);
        let cut = (pause + speech) / 2;
        if cut >= start + eager.min_chunk
            && speech - pause >= eager.min_gap
            && samples - speech >= eager.min_rest
        {
            cuts.push(cut);
            start = cut;
        }
    }
    cuts
}

/// murmur: what to multiply a recording by before the voice detector scores
/// it. A quiet microphone (a peak of 3 % was seen on a line-in) scores under
/// the detector's threshold and loses the soft start of each sentence. Only
/// the scoring is amplified: the decoder gets the recording as it is.
// ponytail: one gain for the whole track, from its peak; a single click keeps
// a quiet track quiet. Use a high percentile if that shows up.
pub fn scoring_gain(audio: &[f32]) -> f32 {
    const TARGET_PEAK: f32 = 0.5;
    const MAX_GAIN: f32 = 40.0;
    const SILENCE: f32 = 1e-4;
    let peak = audio.iter().fold(0.0f32, |max, x| max.max(x.abs()));
    if peak < SILENCE {
        return 1.0;
    }
    (TARGET_PEAK / peak).clamp(1.0, MAX_GAIN)
}

/// murmur: where the speech is in a recording that is mostly silence, such as
/// one track of a meeting. Each span is decoded on its own, so silence is
/// never decoded and a span's position dates its text.
///
/// Speech segments are joined across pauses shorter than `SPAN_GAP`, and a
/// span still under `SPAN_MIN` also takes a segment up to `SPAN_REACH` away,
/// so that a lone "oui" keeps some context. No span is longer than
/// `SPAN_MAX`; a longer stretch of unbroken speech is split evenly.
pub fn speech_spans(probs: &[f32], frame_samples: usize, samples: usize) -> Vec<Range<usize>> {
    const SPAN_MAX: usize = 30 * RATE;
    const SPAN_MIN: usize = 3 * RATE;
    const SPAN_GAP: usize = 400 * RATE / 1000;
    const SPAN_REACH: usize = 2 * RATE;
    const SPAN_PAD: usize = 200 * RATE / 1000;

    let mut spans: Vec<Range<usize>> = Vec::new();
    for segment in speech_segments(probs, frame_samples, samples) {
        let pieces = segment.len().div_ceil(SPAN_MAX).max(1);
        let piece = segment.len().div_ceil(pieces);
        for i in 0..pieces {
            let part =
                segment.start + i * piece..(segment.start + (i + 1) * piece).min(segment.end);
            match spans.last_mut() {
                Some(span)
                    if part.end - span.start <= SPAN_MAX
                        && (part.start - span.end < SPAN_GAP
                            || (span.len() < SPAN_MIN && part.start - span.end < SPAN_REACH)) =>
                {
                    span.end = part.end
                }
                _ => spans.push(part),
            }
        }
    }
    // A little air around each span, never into its neighbours.
    for i in 0..spans.len() {
        let floor = if i == 0 { 0 } else { spans[i - 1].end };
        let ceiling = spans.get(i + 1).map_or(samples, |next| next.start);
        spans[i].start = spans[i].start.saturating_sub(SPAN_PAD).max(floor);
        spans[i].end = (spans[i].end + SPAN_PAD).min(ceiling);
    }
    spans
}

/// Makes a fresh scorer for one clip.
pub type MakeScorer = Box<dyn Fn() -> Result<Box<dyn SpeechScorer>> + Send>;

/// Cuts audio into chunks at pauses as it arrives, and hands each back once
/// its cut is certain, so it can be decoded while the user is still
/// speaking. Pushed all at once, a clip is cut exactly as it is live: the
/// same scores and the same plan.
///
/// If the audio can't be scored (the VAD fails to load or to run), nothing
/// more is cut and the rest is one chunk: chunking only places cuts, so the
/// audio is still decoded, as it would be without chunking.
pub struct Chunker {
    make_scorer: MakeScorer,
    /// Cuts at short pauses too; see [`EagerCuts`].
    eager: Option<EagerCuts>,
    /// Made the first time audio has to be scored, so a clip short enough to
    /// be one chunk never loads a VAD.
    scorer: Option<Box<dyn SpeechScorer>>,
    /// The scorer's frame size, once it is made.
    frame_samples: usize,
    /// Set when scoring fails: no more cuts.
    uncut: bool,
    /// Audio from `start` on; everything before it is already in a chunk.
    pending: Vec<f32>,
    /// One speech probability per whole frame from the beginning. Audio is
    /// only scored once a cut has to be planned, so a clip short enough to
    /// be one chunk is never scored.
    probs: Vec<f32>,
    start: usize,
    len: usize,
}

impl Chunker {
    /// `make_scorer` must make a fresh scorer: scores carry on from what it
    /// saw before.
    pub fn new(make_scorer: MakeScorer) -> Self {
        Self {
            make_scorer,
            eager: None,
            scorer: None,
            frame_samples: 0,
            uncut: false,
            pending: Vec::new(),
            probs: Vec::new(),
            start: 0,
            len: 0,
        }
    }

    /// Also cuts at short pauses, as soon as each is certain.
    pub fn with_eager_cuts(mut self, eager: Option<EagerCuts>) -> Self {
        self.eager = eager;
        self
    }

    /// The least audio waiting that a cut could come out of.
    fn cut_floor(&self) -> usize {
        self.eager
            .map_or(MAX_CHUNK_SAMPLES + LOOKAHEAD_SAMPLES, |eager| {
                eager.min_chunk + eager.min_rest
            })
    }

    /// Samples pushed so far, chunked or not. A caller checks this against
    /// the whole recording before trusting the chunks.
    pub fn samples(&self) -> usize {
        self.len
    }

    /// Adds audio. Returns the chunks whose cuts this made certain, in order.
    /// A whole clip pushed at once is moved in, not copied.
    pub fn push(&mut self, pcm: impl Into<Vec<f32>>) -> Vec<Vec<f32>> {
        let pcm = pcm.into();
        self.len += pcm.len();
        if self.pending.is_empty() {
            self.pending = pcm;
        } else {
            self.pending.extend_from_slice(&pcm);
        }
        if self.uncut || self.len - self.start <= self.cut_floor() {
            return Vec::new();
        }
        // Plan over whole frames only; a partial one waits for the rest.
        let scored = match self.score(false) {
            Ok(scored) => scored,
            Err(e) => {
                self.stop_cutting(e);
                return Vec::new();
            }
        };
        let segments = speech_segments(&self.probs, self.frame_samples, scored);
        let mut chunks = Vec::new();
        if let Some(eager) = self.eager {
            for cut in plan_eager_cuts(&segments, scored, self.start, eager) {
                chunks.push(self.take_until(cut));
            }
        }
        // The long-form plan, for what eager cuts left too long. A pause still
        // open at the end moves its midpoint as it grows: wait for speech.
        if scored - self.start <= MAX_CHUNK_SAMPLES + LOOKAHEAD_SAMPLES
            || segments.last().map(|segment| segment.end) != Some(scored)
        {
            return chunks;
        }
        // One plan, committed while each cut's whole window plus the lookahead
        // is scored.
        let cuts = plan_cuts(&cut_candidates(&segments, scored), scored, self.start);
        for cut in cuts {
            if scored - self.start <= MAX_CHUNK_SAMPLES + LOOKAHEAD_SAMPLES {
                break;
            }
            chunks.push(self.take_until(cut));
        }
        chunks
    }

    /// Cuts what is left and returns the remaining chunks, in order. Nothing
    /// more is pushed after.
    pub fn finish(&mut self) -> Vec<Vec<f32>> {
        let mut chunks = Vec::new();
        if !self.uncut && self.len - self.start > MAX_CHUNK_SAMPLES {
            match self.score(true) {
                Ok(_) => {
                    let segments = speech_segments(&self.probs, self.frame_samples, self.len);
                    let cuts =
                        plan_cuts(&cut_candidates(&segments, self.len), self.len, self.start);
                    for cut in cuts {
                        chunks.push(self.take_until(cut));
                    }
                }
                Err(e) => self.stop_cutting(e),
            }
        }
        if self.len > self.start {
            chunks.push(self.take_until(self.len));
        }
        chunks
    }

    /// Scores every frame not yet scored, making the scorer first if this is
    /// the first time: whole frames only, or with `pad_last` the partial last
    /// frame too, zero padded. Returns how many samples are scored.
    fn score(&mut self, pad_last: bool) -> Result<usize> {
        if self.scorer.is_none() {
            // Nothing is cut before the first score, so a fresh scorer starts
            // at the first sample, as it must.
            debug_assert!(self.start == 0 && self.probs.is_empty());
            let scorer = (self.make_scorer)()?;
            self.frame_samples = scorer.frame_samples();
            assert!(self.frame_samples > 0, "VAD frame size must be non-zero");
            self.scorer = Some(scorer);
        }
        let scorer = self.scorer.as_mut().expect("the scorer was made above");
        let frame = self.frame_samples;
        let scored = self.probs.len() * frame;
        // Cuts only fall in scored audio, so its unscored rest is pending.
        let from = scored - self.start;
        let whole = (self.len - scored) / frame * frame;
        if whole > 0 {
            self.probs
                .extend(scorer.score(&self.pending[from..from + whole])?);
        }
        if pad_last && self.len > scored + whole {
            let mut tail = self.pending[from + whole..].to_vec();
            tail.resize(frame, 0.0);
            self.probs.extend(scorer.score(&tail)?);
            return Ok(self.len);
        }
        Ok(scored + whole)
    }

    /// Scoring failed: nothing more is cut, so the rest is one chunk.
    fn stop_cutting(&mut self, e: anyhow::Error) {
        warn!(
            "Voice activity detection failed at {:.1}s; decoding the rest in one piece: {:#}",
            seconds(self.len),
            e
        );
        self.uncut = true;
    }

    fn take_until(&mut self, cut: usize) -> Vec<f32> {
        debug!(
            "Long-form chunk: {:.1}-{:.1}s",
            seconds(self.start),
            seconds(cut)
        );
        let chunk = self.pending.drain(..cut - self.start).collect();
        self.start = cut;
        chunk
    }
}

/// Scripts written without spaces between words, and CJK punctuation.
static UNSPACED: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"[\p{Han}\p{Hiragana}\p{Katakana}\p{Bopomofo}\p{Thai}\p{Lao}\p{Khmer}\p{Myanmar}\x{3000}-\x{303f}\x{ff00}-\x{ffef}]",
    )
    .unwrap()
});

fn is_unspaced(c: char) -> bool {
    UNSPACED.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Chunk texts in order: a space between two chunks unless either side is
/// unspaced script.
pub fn join_transcripts<S: AsRef<str>>(texts: &[S]) -> String {
    let mut joined = String::new();
    let mut last: Option<char> = None;
    for text in texts {
        let text = text.as_ref().trim();
        let Some(first) = text.chars().next() else {
            continue;
        };
        if last.is_some_and(|last| !is_unspaced(last) && !is_unspaced(first)) {
            joined.push(' ');
        }
        joined.push_str(text);
        last = text.chars().last();
    }
    joined
}

fn seconds(samples: usize) -> f64 {
    samples as f64 / RATE as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_toolkit::vad::{VadFrame, VoiceActivityDetector};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const FRAME: usize = 512;

    fn s(seconds: f64) -> usize {
        (seconds * RATE as f64).round() as usize
    }

    /// Frame probabilities: speech everywhere except the given pauses, in seconds.
    fn probs_with_pauses(seconds: f64, pauses: &[(f64, f64)]) -> Vec<f32> {
        (0..s(seconds) / FRAME)
            .map(|i| {
                let at = (i * FRAME) as f64 / RATE as f64;
                if pauses.iter().any(|&(start, end)| at >= start && at < end) {
                    0.0
                } else {
                    1.0
                }
            })
            .collect()
    }

    /// Cut positions, in tenths of a second.
    fn plan(seconds: f64, pauses: &[(f64, f64)]) -> Vec<f64> {
        let samples = s(seconds);
        let segments = speech_segments(&probs_with_pauses(seconds, pauses), FRAME, samples);
        plan_cuts(&cut_candidates(&segments, samples), samples, 0)
            .into_iter()
            .map(|cut| (cut as f64 / RATE as f64 * 10.0).round() / 10.0)
            .collect()
    }

    fn lengths(chunks: &[Vec<f32>]) -> Vec<usize> {
        chunks.iter().map(Vec::len).collect()
    }

    /// Where chunks end, except the last, in tenths of a second.
    fn cuts(chunks: &[Vec<f32>]) -> Vec<f64> {
        let mut end = 0;
        chunks[..chunks.len().saturating_sub(1)]
            .iter()
            .map(|chunk| {
                end += chunk.len();
                (end as f64 / RATE as f64 * 10.0).round() / 10.0
            })
            .collect()
    }

    #[test]
    fn cuts_prefer_long_pauses_near_30s() {
        assert!(
            plan(40.0, &[(20.0, 21.0)]).is_empty(),
            "40 s or less is never cut"
        );
        // A 1 s pause at 28-29 s beats a short one right at 30 s; 41.5 s
        // remain, so cut again.
        assert_eq!(
            plan(70.0, &[(28.0, 29.0), (30.0, 30.2), (55.0, 56.0)]),
            vec![28.5, 55.5]
        );
        // Without any pause, cuts are hard 40 s ones.
        assert_eq!(plan(100.0, &[]), vec![40.0, 80.0]);
        // A pause under 5 s in is never used.
        assert_eq!(plan(60.0, &[(2.0, 3.0)]), vec![40.0]);
    }

    #[test]
    fn cuts_avoid_leaving_a_short_last_chunk() {
        // The pause at 38 s would leave 4 s, so the weaker one at 10 s wins.
        assert_eq!(plan(42.0, &[(9.8, 10.2), (37.5, 38.5)]), vec![10.0]);
        // Without a pause, a short rest is split evenly instead of cut at 40 s.
        assert_eq!(plan(84.0, &[]), vec![40.0, 62.0]);
        // A pause that leaves a short rest still beats cutting mid-speech.
        assert_eq!(plan(40.5, &[(38.8, 39.2)]), vec![39.0]);
    }

    #[test]
    fn joins_put_spaces_only_between_spaced_scripts() {
        assert_eq!(
            join_transcripts(&[" Hello there. ", "", "General Kenobi."]),
            "Hello there. General Kenobi."
        );
        assert_eq!(
            join_transcripts(&["今天天气很好。", "我们去公园吧。"]),
            "今天天气很好。我们去公园吧。"
        );
        assert_eq!(join_transcripts(&["I said", "你好"]), "I said你好");
        assert_eq!(
            join_transcripts(&["안녕하세요.", "반갑습니다."]),
            "안녕하세요. 반갑습니다."
        );
        // CJK Extension B, outside the Basic Multilingual Plane.
        assert_eq!(join_transcripts(&["你好𠀀", "我们"]), "你好𠀀我们");
    }

    /// Scores each frame with its first sample, so a test clip carries its
    /// own probabilities. Counts the frames it scores, and fails on the
    /// `fail_on`th call (from 0).
    struct ScriptedScorer {
        scored: Arc<AtomicUsize>,
        calls: usize,
        fail_on: Option<usize>,
    }

    impl VoiceActivityDetector for ScriptedScorer {
        fn push_frame<'a>(&'a mut self, _frame: &'a [f32]) -> Result<VadFrame<'a>> {
            unreachable!("chunking only scores")
        }

        fn frame_samples(&self) -> usize {
            FRAME
        }
    }

    impl SpeechScorer for ScriptedScorer {
        fn score(&mut self, frames: &[f32]) -> Result<Vec<f32>> {
            assert!(frames.len().is_multiple_of(FRAME), "whole frames only");
            self.calls += 1;
            if self.fail_on == Some(self.calls - 1) {
                anyhow::bail!("scripted VAD failure");
            }
            self.scored
                .fetch_add(frames.len() / FRAME, Ordering::Relaxed);
            Ok(frames.chunks(FRAME).map(|frame| frame[0]).collect())
        }
    }

    /// How many scorers a chunker made, and how many frames they scored.
    #[derive(Clone, Default)]
    struct Counts {
        made: Arc<AtomicUsize>,
        scored: Arc<AtomicUsize>,
    }

    fn scripted(fail_on: Option<usize>) -> (Chunker, Counts) {
        let counts = Counts::default();
        let make = {
            let counts = counts.clone();
            move || {
                counts.made.fetch_add(1, Ordering::Relaxed);
                let scorer = ScriptedScorer {
                    scored: Arc::clone(&counts.scored),
                    calls: 0,
                    fail_on,
                };
                Ok(Box::new(scorer) as Box<dyn SpeechScorer>)
            }
        };
        (Chunker::new(Box::new(make)), counts)
    }

    fn chunker() -> (Chunker, Counts) {
        scripted(None)
    }

    /// Audio whose every frame holds its own probability.
    fn clip(probs: &[f32]) -> Vec<f32> {
        probs.iter().flat_map(|&p| [p; FRAME]).collect()
    }

    /// 100 s of audio, with pauses at 29-30 s and 58-59 s.
    fn long_clip() -> Vec<f32> {
        clip(&probs_with_pauses(100.0, &[(29.0, 30.0), (58.0, 59.0)]))
    }

    #[test]
    fn live_chunks_arrive_before_the_end_at_the_same_cuts() {
        // A partial last frame, scored padded.
        let mut pcm = long_clip();
        pcm.extend([1.0; 100]);
        let (mut once, _) = chunker();
        let mut offline = once.push(&pcm[..]);
        offline.extend(once.finish());
        // The pauses' midpoints, then the 41.5 s left split evenly.
        assert_eq!(cuts(&offline), vec![29.5, 58.5, 79.3]);

        // Pieces that split frames, as the recorder's do.
        let (mut chunker, counts) = chunker();
        let mut live = Vec::new();
        for piece in pcm.chunks(FRAME * 3 + 7) {
            live.extend(chunker.push(piece));
        }
        // A cut is made whenever more than 45 s is waiting: 2 of the 4 chunks
        // before the end.
        assert_eq!(live.len(), 2, "chunks are ready while audio still arrives");
        live.extend(chunker.finish());
        assert_eq!(lengths(&live), lengths(&offline));
        assert_eq!(live.concat(), pcm, "every sample once, in order");

        // One stateful scorer for the clip, scoring each frame once.
        assert_eq!(counts.made.load(Ordering::Relaxed), 1);
        assert_eq!(
            counts.scored.load(Ordering::Relaxed),
            pcm.len().div_ceil(FRAME)
        );
    }

    #[test]
    fn live_cuts_wait_for_a_pause_to_end() {
        // At 45 s the pause so far is 34-45 s, a cut at 39.5 s; the whole
        // pause's midpoint, 42 s, is out of reach, so the plan cuts at 40 s.
        let pcm = clip(&probs_with_pauses(90.0, &[(34.0, 50.0)]));
        let planned = vec![s(40.0), s(40.0), pcm.len() - s(80.0)];

        let (mut chunker, _) = chunker();
        let mut live = Vec::new();
        for piece in pcm.chunks(16 * FRAME) {
            live.extend(chunker.push(piece));
        }
        live.extend(chunker.finish());
        assert_eq!(lengths(&live), planned);
    }

    #[test]
    fn eager_cuts_fall_at_pauses_while_a_short_dictation_is_recorded() {
        // 9 s: a pause too short to cut at 2 s, a real one at 4-4.6 s, and one
        // at 7.8-8.4 s with too little speech after it.
        let pcm = clip(&probs_with_pauses(
            9.0,
            &[(2.0, 2.2), (4.0, 4.6), (7.8, 8.4)],
        ));
        let eager = Some(EagerCuts::default());

        let (once, _) = chunker();
        let mut once = once.with_eager_cuts(eager);
        let mut offline = once.push(&pcm[..]);
        offline.extend(once.finish());
        assert_eq!(cuts(&offline), vec![4.3]);

        let (live, _) = chunker();
        let mut live = live.with_eager_cuts(eager);
        let mut before_the_end = Vec::new();
        for piece in pcm.chunks(FRAME * 3 + 7) {
            before_the_end.extend(live.push(piece));
        }
        assert_eq!(before_the_end.len(), 1, "the first chunk is out early");
        before_the_end.extend(live.finish());
        assert_eq!(lengths(&before_the_end), lengths(&offline));
        assert_eq!(before_the_end.concat(), pcm, "every sample once, in order");
    }

    #[test]
    fn speech_spans_skip_silence_and_keep_their_place() {
        // Speech at 10-12 s and 12.2-16 s (one span: the pause is short), a
        // lone word at 60-60.5 s, then 70 s of unbroken speech from 100 s.
        let probs: Vec<f32> = (0..s(180.0) / FRAME)
            .map(|i| {
                let at = (i * FRAME) as f64 / RATE as f64;
                let speech = (10.0..12.0).contains(&at)
                    || (12.2..16.0).contains(&at)
                    || (60.0..60.5).contains(&at)
                    || (100.0..170.0).contains(&at);
                if speech {
                    1.0
                } else {
                    0.0
                }
            })
            .collect();
        let spans = speech_spans(&probs, FRAME, s(180.0));
        let seconds: Vec<(f64, f64)> = spans
            .iter()
            .map(|span| {
                (
                    (span.start as f64 / RATE as f64).round(),
                    (span.end as f64 / RATE as f64).round(),
                )
            })
            .collect();
        assert_eq!(
            seconds,
            vec![
                (10.0, 16.0),
                (60.0, 61.0),
                (100.0, 123.0),
                (123.0, 147.0),
                (147.0, 170.0)
            ]
        );
        assert!(spans.iter().all(|span| span.len() <= 31 * RATE));
        assert!(spans.windows(2).all(|pair| pair[0].end <= pair[1].start));
    }

    #[test]
    fn eager_cuts_parse_seconds_and_reject_the_rest() {
        assert_eq!(EagerCuts::parse("3, 0.4,1"), Some(EagerCuts::default()));
        assert_eq!(EagerCuts::parse("3,0.4"), None);
        assert_eq!(EagerCuts::parse("3,-1,1"), None);
        assert_eq!(EagerCuts::parse("a,b,c"), None);
    }

    #[test]
    fn audio_that_is_one_chunk_never_loads_a_vad() {
        let probs = probs_with_pauses(40.0, &[(20.0, 21.0)]);
        let pcm = clip(&probs);
        let (mut chunker, counts) = chunker();
        for frame in pcm.chunks(FRAME) {
            assert!(chunker.push(frame).is_empty());
        }
        assert_eq!(lengths(&chunker.finish()), vec![pcm.len()]);
        assert_eq!(counts.made.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_vad_failure_leaves_the_rest_in_one_piece() {
        // The VAD fails on its second score, after the first chunk is out.
        let pcm = long_clip();
        let (mut chunker, _) = scripted(Some(1));
        let mut chunks = Vec::new();
        for frame in pcm.chunks(FRAME) {
            chunks.extend(chunker.push(frame));
        }
        assert_eq!(chunks.len(), 1);
        chunks.extend(chunker.finish());
        assert_eq!(cuts(&chunks), vec![29.5]);
        assert_eq!(chunks.concat(), pcm, "no audio lost");
    }

    #[test]
    fn a_quiet_track_is_raised_for_scoring_and_a_normal_one_left_alone() {
        assert_eq!(scoring_gain(&[0.0, 0.025, -0.02]), 20.0);
        assert_eq!(scoring_gain(&[0.0, 0.001]), 40.0, "the gain has a ceiling");
        assert_eq!(scoring_gain(&[0.3, -0.8]), 1.0, "never turned down");
        assert_eq!(scoring_gain(&[0.0; 16]), 1.0, "silence stays silence");
        assert_eq!(scoring_gain(&[]), 1.0);
    }

    /// Where the voice detector hears speech in a real recording, at its own
    /// level and brought to a normal one. Says times and scores, never words.
    /// `MURMUR_WAV=<file> cargo test spans_of_a_real_recording -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a 16 kHz mono WAV in MURMUR_WAV"]
    fn spans_of_a_real_recording() {
        use crate::audio_toolkit::vad::{SileroVad, SpeechScorer};
        let wav = std::env::var("MURMUR_WAV").expect("MURMUR_WAV names the file");
        let audio = crate::audio_toolkit::read_wav_samples(&wav).unwrap();
        for gain in [1.0, scoring_gain(&audio)] {
            let mut vad =
                SileroVad::new("resources/models/silero-vad-v6.2-F32.gguf", THRESHOLD).unwrap();
            let frame = vad.frame_samples();
            let mut scaled: Vec<f32> = audio.iter().map(|x| x * gain).collect();
            scaled.resize(scaled.len().div_ceil(frame) * frame, 0.0);
            let probs = vad.score(&scaled).unwrap();
            let seconds = |n: usize| n as f64 / RATE as f64;
            let spans: Vec<String> = speech_spans(&probs, frame, audio.len())
                .iter()
                .map(|span| format!("{:.1}-{:.1}", seconds(span.start), seconds(span.end)))
                .collect();
            // The best score of each two seconds.
            let best: Vec<String> = probs
                .chunks(2 * RATE / frame)
                .map(|c| format!("{:.2}", c.iter().fold(0.0f32, |m, p| m.max(*p))))
                .collect();
            println!("gain {gain:.1}: spans {spans:?}\n  best score per 2 s {best:?}");
        }
    }
}
