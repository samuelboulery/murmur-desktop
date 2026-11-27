//! Background transcription, always chunked: chunks are the unit of
//! progress, of yielding to dictation, and of retry.

use anyhow::Result;
use log::{debug, info, warn};
use std::time::Instant;
use transcribe_cpp::Transcript;

use super::{
    agreed_language, engine_error, post_process_transcription_text, real_time_factor, BatchContext,
    Transcription, TranscriptionManager,
};
use crate::audio_toolkit::chunking::{scoring_gain, speech_spans, Chunker};
use crate::engine_supervisor::EngineError;
use crate::managers::audio::create_detector;

/// Tries per chunk when a dictation's cancel interrupts it.
const MAX_CHUNK_ATTEMPTS: usize = 3;

/// Audio handed to the chunker at a time: the first chunk is transcribed
/// without scoring the whole file first. Cuts match the whole-file plan (a
/// rare short blip at a feed boundary can nudge one within its pause).
const FEED_SAMPLES: usize = 60 * 16_000;

/// Frames scored between two checks of [`ChunkControl::proceed`]: about a
/// minute of audio.
const SCORE_FRAMES: usize = 2_000;

/// murmur: one stretch of speech in a long recording and what was said in it.
#[derive(Debug, Clone, PartialEq)]
pub struct SpokenSpan {
    /// In samples of 16 kHz audio.
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// murmur: the speech of a recording, span by span.
pub struct SpeechTranscription {
    pub spans: Vec<SpokenSpan>,
    /// The language it ran in.
    pub language: String,
}

/// What a background transcription asks of whoever runs it.
pub trait ChunkControl {
    /// Called before each feed to the chunker and before each chunk is
    /// decoded. Blocks while dictation is using the engine; `false` stops the
    /// transcription.
    fn proceed(&self) -> bool;
    /// `done` of `total` samples are transcribed.
    fn progress(&self, done: usize, total: usize);
}

impl TranscriptionManager {
    /// Transcribe `audio` chunk by chunk with the selected model, one
    /// paragraph per chunk. `None` if `control` stopped it.
    pub fn transcribe_in_chunks(
        &self,
        audio: Vec<f32>,
        control: &dyn ChunkControl,
    ) -> Result<Option<Transcription>> {
        let started = Instant::now();
        let total = audio.len();
        if total == 0 {
            return Ok(Some(Transcription {
                text: String::new(),
                language: None,
            }));
        }

        self.touch_activity();
        self.initiate_model_load(false);
        // Read once: the model can't change until the job ends.
        let BatchContext {
            settings,
            active_model,
            setup,
            ..
        } = self.batch_context(&audio, None)?;

        let backend = settings.vad_backend;
        let app_handle = self.app_handle.clone();
        let mut chunker = Chunker::new(Box::new(move || create_detector(backend, &app_handle)));
        let mut pieces = audio.chunks(FEED_SAMPLES);

        let mut transcripts: Vec<Transcript> = Vec::new();
        let mut done = 0;
        control.progress(done, total);
        loop {
            // Scoring waits out dictation too, and stops on cancel.
            if !control.proceed() {
                return Ok(None);
            }
            let (chunks, last) = match pieces.next() {
                Some(piece) => (chunker.push(piece), false),
                None => (chunker.finish(), true),
            };
            for chunk in chunks {
                let len = chunk.len();
                let mut attempts = 0;
                let transcript = loop {
                    if !control.proceed() {
                        return Ok(None);
                    }
                    attempts += 1;
                    // A fresh mark per chunk: a dictation's cancel stops only
                    // the chunk it caught, which is then tried again.
                    let mark = self.engine.cancel_mark();
                    match self.run_batch(mark, chunk.clone(), &setup.run_options, &active_model) {
                        Ok(transcript) => break transcript,
                        Err(EngineError::Cancelled) if attempts < MAX_CHUNK_ATTEMPTS => {
                            warn!("A background chunk was cancelled; trying it again");
                        }
                        Err(e) => return Err(engine_error(e)),
                    }
                };
                transcripts.push(transcript);
                done += len;
                control.progress(done, total);
            }
            if last {
                break;
            }
        }

        debug!("Transcribed {} chunks in the background", transcripts.len());
        let language = setup.spoken_language(agreed_language(&transcripts).as_deref());
        let paragraphs: Vec<String> = transcripts
            .into_iter()
            .map(|t| {
                let output_language = setup.output_language(&settings, t.language);
                post_process_transcription_text(
                    t.text,
                    &settings,
                    setup.custom_words_prompted(),
                    &output_language,
                    &setup.languages,
                )
            })
            .filter(|p| !p.trim().is_empty())
            .collect();

        let elapsed_secs = started.elapsed().as_secs_f64();
        let audio_secs = total as f64 / 16_000.0;
        info!(
            "Background transcription of {:.1}s of audio in {} paragraphs took {:.1}s ({:.1}x real time)",
            audio_secs,
            paragraphs.len(),
            elapsed_secs,
            real_time_factor(audio_secs, elapsed_secs)
        );
        Ok(Some(Transcription {
            text: paragraphs.join("\n\n"),
            language: Some(language),
        }))
    }

    /// murmur: transcribe the speech of a recording that is mostly silence,
    /// such as one track of a meeting. The spans where a voice is heard are
    /// each decoded on their own, so silence is never decoded and every text
    /// keeps its place in the recording. Spans with no text are left out.
    /// `None` if `control` stopped it.
    pub fn transcribe_speech(
        &self,
        audio: &[f32],
        control: &dyn ChunkControl,
    ) -> Result<Option<SpeechTranscription>> {
        self.transcribe_speech_with(audio, None, control, &|spans| spans)
    }

    /// `transcribe_speech` in `language` (`None` or "auto": the dictation's).
    pub fn transcribe_speech_in(
        &self,
        audio: &[f32],
        language: Option<&str>,
        control: &dyn ChunkControl,
    ) -> Result<Option<SpeechTranscription>> {
        self.transcribe_speech_with(audio, language, control, &|spans| spans)
    }

    /// murmur: [`Self::transcribe_speech`], where `plan` turns the spans the
    /// voice detector found (in samples) into the units decoded, such as
    /// spans cut where the voice changes (`meetings::voices`). A unit outside
    /// the recording is dropped.
    pub fn transcribe_speech_planned(
        &self,
        audio: &[f32],
        control: &dyn ChunkControl,
        plan: &dyn Fn(Vec<std::ops::Range<usize>>) -> Vec<std::ops::Range<usize>>,
    ) -> Result<Option<SpeechTranscription>> {
        self.transcribe_speech_with(audio, None, control, plan)
    }

    fn transcribe_speech_with(
        &self,
        audio: &[f32],
        language: Option<&str>,
        control: &dyn ChunkControl,
        plan: &dyn Fn(Vec<std::ops::Range<usize>>) -> Vec<std::ops::Range<usize>>,
    ) -> Result<Option<SpeechTranscription>> {
        let started = Instant::now();
        let total = audio.len();
        self.touch_activity();
        self.initiate_model_load(false);
        let BatchContext {
            settings,
            active_model,
            setup,
            ..
        } = self.batch_context(audio, language)?;

        // Where the speech is.
        let mut scorer = create_detector(settings.vad_backend, &self.app_handle)?;
        let frame = scorer.frame_samples();
        let mut probs: Vec<f32> = Vec::with_capacity(total / frame + 1);
        let gain = scoring_gain(audio);
        for block in audio.chunks(SCORE_FRAMES * frame) {
            if !control.proceed() {
                return Ok(None);
            }
            // Only the recording's last frame can be partial.
            let mut block: Vec<f32> = block.iter().map(|sample| sample * gain).collect();
            block.resize(block.len().div_ceil(frame) * frame, 0.0);
            probs.extend(scorer.score(&block)?);
        }
        let spans: Vec<_> = plan(speech_spans(&probs, frame, total))
            .into_iter()
            .filter(|span| span.start < span.end && span.end <= total)
            .collect();
        debug!(
            "Found {} speech spans in {:.1}s of audio (scored at {gain:.1} times its level)",
            spans.len(),
            total as f64 / 16_000.0
        );

        let mut spoken = Vec::new();
        let mut languages: Vec<Transcript> = Vec::new();
        control.progress(0, total);
        for span in spans {
            let mut attempts = 0;
            let transcript = loop {
                if !control.proceed() {
                    return Ok(None);
                }
                attempts += 1;
                let mark = self.engine.cancel_mark();
                match self.run_batch(
                    mark,
                    audio[span.clone()].to_vec(),
                    &setup.run_options,
                    &active_model,
                ) {
                    Ok(transcript) => break transcript,
                    Err(EngineError::Cancelled) if attempts < MAX_CHUNK_ATTEMPTS => {
                        warn!("A background span was cancelled; trying it again");
                    }
                    Err(e) => return Err(engine_error(e)),
                }
            };
            let output_language = setup.output_language(&settings, transcript.language.clone());
            let text = post_process_transcription_text(
                transcript.text.clone(),
                &settings,
                setup.custom_words_prompted(),
                &output_language,
                &setup.languages,
            );
            languages.push(transcript);
            if !text.trim().is_empty() {
                spoken.push(SpokenSpan {
                    start: span.start,
                    end: span.end,
                    text: text.trim().to_string(),
                });
            }
            control.progress(span.end, total);
        }
        control.progress(total, total);

        let language = setup
            .spoken_language(agreed_language(&languages).as_deref())
            .intent()
            .to_string();
        info!(
            "Speech transcription of {:.1}s of audio in {} spans took {:.1}s",
            total as f64 / 16_000.0,
            spoken.len(),
            started.elapsed().as_secs_f64()
        );
        Ok(Some(SpeechTranscription {
            spans: spoken,
            language,
        }))
    }
}
