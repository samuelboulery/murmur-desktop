//! murmur: what happens to a meeting once it is recorded. Each track is
//! transcribed where a voice is heard, the tracks are interleaved into one
//! conversation, and the result is a project in the Mac app's library format.
//! The summary, its title and its actions come after, from a text model.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, SubsecRound, Utc};
use log::{info, warn};
use murmur_core::summary::{self, SummaryError, SummaryOptions, Template};
use murmur_core::tracks::{self, Track};
use murmur_core::voices::{Span, Turn};
use murmur_core::{actions, editing, DetailedSegment, MeetingInfo, Project, Segment};
use tauri::AppHandle;

use super::voices::{self, ToolWav, VoicePass};
use crate::audio_toolkit::read_wav_samples;
use crate::managers::transcription::{ChunkControl, SpokenSpan, TranscriptionManager};
use crate::settings::{get_settings, AppSettings, PostProcessApiFormat, PostProcessProvider};

const RATE: f64 = 16_000.0;

/// One recorded track to transcribe.
pub struct TrackAudio<'a> {
    pub label: &'a str,
    pub path: &'a Path,
    /// The others' track: its voices are told apart. Never the "Moi" one.
    pub voices: bool,
}

/// The tracks' speech, ready to interleave.
pub struct Transcribed {
    pub tracks: Vec<Track>,
    pub language: String,
    /// The longest track, in seconds.
    pub audio_secs: f64,
    /// Why the voices were not told apart, or not recognized: the meeting
    /// is transcribed all the same, and the user is told.
    pub voices_problem: Option<String>,
}

fn milliseconds(samples: usize) -> i64 {
    (samples as f64 * 1000.0 / RATE).round() as i64
}

/// A track's spans as the library's segments. No words: this engine dates
/// spans, not words.
pub fn track_from_spans(label: &str, spans: &[SpokenSpan]) -> Track {
    Track {
        label: label.to_string(),
        segments: spans
            .iter()
            .map(|span| DetailedSegment {
                segment: Segment::new(
                    span.text.as_str(),
                    milliseconds(span.start),
                    milliseconds(span.end),
                ),
                words: Vec::new(),
            })
            .collect(),
        speakers: Vec::new(),
    }
}

/// Transcribes each track in turn. `control(label)` makes the control one
/// track reports to. `None` if a control stopped it.
///
/// With `voices`, the voices of a track marked `voices` are told apart
/// first (`separating` follows it, 0 to 100); the track is then decoded in
/// units of one voice and each segment carries its voice's name, as on the
/// Mac (VueFichiers.swift). A failure of the helper leaves the track with
/// its label and is said in `voices_problem`, never fails the meeting.
pub fn transcribe_tracks<'c>(
    tm: &TranscriptionManager,
    audio: &[TrackAudio<'_>],
    control: impl Fn(&str) -> Box<dyn ChunkControl + 'c>,
    voices: Option<&VoicePass<'_>>,
    separating: &dyn Fn(u8),
) -> Result<Option<Transcribed>> {
    let mut tracks = Vec::new();
    let mut language = String::new();
    let mut audio_secs: f64 = 0.0;
    let mut voices_problem = None;
    for track in audio {
        let samples = read_wav_samples(track.path)
            .with_context(|| format!("Failed to read {}", track.path.display()))?;
        audio_secs = audio_secs.max(samples.len() as f64 / RATE);
        let pass = voices.filter(|_| track.voices);
        let separated = pass.and_then(|pass| match track_turns(pass, track.path, separating) {
            Ok(found) => found,
            Err(e) => {
                warn!("Voices of the {} track not told apart: {e}", track.label);
                voices_problem = Some(format!(
                    "Voices not told apart, the track keeps its label: {e}"
                ));
                None
            }
        });
        let control = control(track.label);
        let speech = match &separated {
            Some((_, turns)) => {
                let energy = voices::energy(&samples);
                let total = samples.len();
                tm.transcribe_speech_planned(&samples, control.as_ref(), &|spans| {
                    voices::plan_in_samples(spans, turns, &energy, total)
                })?
            }
            None => tm.transcribe_speech(&samples, control.as_ref())?,
        };
        let Some(speech) = speech else {
            return Ok(None);
        };
        info!(
            "Meeting track {}: {} spans of speech",
            track.label,
            speech.spans.len()
        );
        if language.is_empty() || language == "auto" {
            language = speech.language;
        }
        let mut transcribed = track_from_spans(track.label, &speech.spans);
        if let (Some(pass), Some((wav, turns))) = (pass, &separated) {
            let spans: Vec<Span> = transcribed
                .segments
                .iter()
                .map(|d| Span::new(d.segment.start, d.segment.end))
                .collect();
            // The helper reads the models again: the step says so, which
            // keeps them from being deleted meanwhile (`delete_aux_models`).
            separating(100);
            let (names, problem) = pass.name(wav.path(), &spans, turns);
            transcribed.speakers = names;
            voices_problem = voices_problem.or(problem);
        }
        tracks.push(transcribed);
    }
    Ok(Some(Transcribed {
        tracks,
        language,
        audio_secs,
        voices_problem,
    }))
}

/// The turns of a track and the WAV they were heard in; `None` when nobody
/// speaks.
fn track_turns(
    pass: &VoicePass<'_>,
    path: &Path,
    progress: &dyn Fn(u8),
) -> Result<Option<(ToolWav, Vec<Turn>)>, voices::VoiceError> {
    let wav = ToolWav::prepare(path)?;
    let turns = pass.turns(wav.path(), progress)?;
    Ok((!turns.is_empty()).then_some((wav, turns)))
}

/// What a meeting is saved with.
pub struct MeetingFacts<'a> {
    /// Empty when the user gave none.
    pub title: &'a str,
    pub started: DateTime<Utc>,
    /// The first track's file, as the Mac app keeps it.
    pub source: Option<&'a Path>,
    pub template: &'a str,
    pub processing_secs: f64,
}

/// The name a meeting has until someone or the text model names it.
pub fn default_title(started: DateTime<Utc>) -> String {
    format!(
        "Réunion du {}",
        murmur_core::export::french_long_date(started, &chrono::Local)
    )
}

/// The library project of a transcribed meeting.
pub fn build_project(facts: &MeetingFacts<'_>, transcribed: Transcribed) -> Project {
    let detailed: Vec<DetailedSegment> = tracks::merge(transcribed.tracks)
        .into_iter()
        .filter(|detailed| !detailed.segment.text.trim().is_empty())
        .collect();
    let segments: Vec<Segment> = detailed.iter().map(|d| d.segment.clone()).collect();
    let title = match facts.title.trim() {
        "" => default_title(facts.started),
        title => title.to_string(),
    };
    let language = match transcribed.language.as_str() {
        "" | "auto" => "fr",
        language => language,
    };
    let mut project = Project::new(title, language, Utc::now().trunc_subsecs(0));
    project.source = facts.source.map(|path| path.to_string_lossy().into_owned());
    project.segments = editing::clean(&segments);
    project.detailed = detailed;
    let mut meeting = MeetingInfo::new(facts.started.trunc_subsecs(0));
    meeting.template = Template::parse(facts.template)
        .unwrap_or(Template::Decisions)
        .as_str()
        .to_string();
    project.meeting = Some(meeting);
    project.audio_duration = Some(transcribed.audio_secs);
    project.processing_duration = Some(facts.processing_secs);
    project
}

/// The text model the summaries go to: the provider, model and key of the
/// post-processing settings.
pub struct TextModel {
    provider: PostProcessProvider,
    model: String,
    api_key: String,
}

impl TextModel {
    /// `None` when no provider or no model is chosen.
    pub fn from_settings(settings: &AppSettings) -> Option<Self> {
        let provider = settings.active_post_process_provider()?.clone();
        let model = settings
            .post_process_models
            .get(&provider.id)
            .map(|model| model.trim().to_string())
            .filter(|model| !model.is_empty())?;
        let api_key = settings
            .post_process_api_keys
            .get(&provider.id)
            .cloned()
            .unwrap_or_default();
        Some(Self {
            provider,
            model,
            api_key,
        })
    }

    /// One answer. Blocks: call it from a thread of its own, never from the
    /// async runtime. The `remote` source of `api::text_model::ask`.
    pub(crate) fn ask(&self, instructions: &str, text: &str) -> Result<String, String> {
        let disable_reasoning = matches!(self.provider.id.as_str(), "custom" | "openrouter");
        let answer = tauri::async_runtime::block_on(async {
            if self.provider.api_format == PostProcessApiFormat::Anthropic {
                crate::llm_client::send_chat_completion(
                    &self.provider,
                    self.api_key.clone(),
                    &self.model,
                    format!("{instructions}\n\n{text}"),
                    disable_reasoning,
                )
                .await
            } else {
                crate::llm_client::send_chat_completion_with_schema(
                    &self.provider,
                    self.api_key.clone(),
                    &self.model,
                    text.to_string(),
                    Some(instructions.to_string()),
                    None,
                    disable_reasoning,
                )
                .await
            }
        })?;
        let answer = answer.ok_or_else(|| "The text model answered nothing".to_string())?;
        Ok(without_thinking(&answer).to_string())
    }
}

/// A reasoning model's leading `<think>...</think>` block is not the answer.
fn without_thinking(answer: &str) -> &str {
    let trimmed = answer.trim();
    match trimmed.strip_prefix("<think>") {
        Some(rest) => rest
            .split_once("</think>")
            .map_or(trimmed, |(_, after)| after.trim()),
        None => trimmed,
    }
}

/// The user's own terms, for the model to spell as they do: the custom
/// words, then what the replacements write.
fn known_terms(settings: &AppSettings) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let replaced = settings.text_replacements.iter().map(|r| &r.to);
    for term in settings.custom_words.iter().chain(replaced) {
        let term = term.trim();
        if !term.is_empty() && !terms.iter().any(|known| known.eq_ignore_ascii_case(term)) {
            terms.push(term.to_string());
        }
    }
    terms
}

fn summary_error(error: SummaryError<String>) -> anyhow::Error {
    match error {
        SummaryError::Ask(message) => anyhow!(message),
        other => anyhow!(other.to_string()),
    }
}

/// Writes the meeting's summary and its actions, and names it when
/// `name_it`. `progress(step, total)` follows the requests.
pub fn summarize(
    app: &AppHandle,
    project: &mut Project,
    template: Template,
    name_it: bool,
    progress: impl FnMut(usize, usize),
) -> Result<()> {
    summarize_with(
        &get_settings(app),
        project,
        template,
        name_it,
        progress,
        |instructions, text| {
            crate::api::text_model::ask(app, instructions, text).map_err(|e| e.message)
        },
    )
}

/// `ask` is the text model: `api::text_model::ask`, the one way to one.
fn summarize_with(
    settings: &AppSettings,
    project: &mut Project,
    template: Template,
    name_it: bool,
    mut progress: impl FnMut(usize, usize),
    ask: impl Fn(&str, &str) -> Result<String, String>,
) -> Result<()> {
    let limit = crate::api::text_model::input_limit(settings);
    let vocabulary = known_terms(settings);
    let mut options = SummaryOptions::new(&project.language, limit);
    options.template = template;
    // The `perso` template reads the user's own instructions
    // (`consigneCompteRendu`, Traitements.swift); other templates ignore them.
    options.custom = &settings.murmur.meeting.summary_instructions;
    options.notes = project.notes.as_deref();
    options.vocabulary = &vocabulary;

    let report = summary::summarize_in_steps(
        &summary::by_turns(&project.segments),
        &options,
        &ask,
        &mut progress,
    )
    .map_err(summary_error)?;

    if name_it {
        // A meeting keeps its date for a name when the model can't name it.
        match summary::title(&project.segments, &project.language, limit, &ask) {
            Ok(title) if !title.is_empty() => project.title = title,
            Ok(_) => {}
            Err(e) => log::warn!("The meeting kept its name: {}", summary_error(e)),
        }
    }
    let meeting = project
        .meeting
        .get_or_insert_with(|| MeetingInfo::new(project.created));
    meeting.template = template.as_str().to_string();
    meeting.actions = actions::replace(&meeting.actions, &actions::extract(&report));
    project.summary = Some(report);
    project.modified = Utc::now().trunc_subsecs(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn span(start_secs: f64, end_secs: f64, text: &str) -> SpokenSpan {
        SpokenSpan {
            start: (start_secs * RATE) as usize,
            end: (end_secs * RATE) as usize,
            text: text.to_string(),
        }
    }

    #[test]
    fn two_tracks_become_one_conversation_in_the_library_format() {
        let others = track_from_spans(
            "Autres",
            &[
                span(1.0, 3.0, "Bonjour à tous."),
                span(8.0, 9.5, "On commence ?"),
            ],
        );
        let me = track_from_spans("Moi", &[span(4.0, 6.0, "Bonjour.")]);
        let started = Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let project = build_project(
            &MeetingFacts {
                title: "",
                started,
                source: Some(Path::new("enregistrements/x/autres/x.wav")),
                template: "equipe",
                processing_secs: 12.0,
            },
            Transcribed {
                tracks: vec![others, me],
                language: "auto".into(),
                audio_secs: 10.0,
                voices_problem: None,
            },
        );

        let texts: Vec<&str> = project.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "Autres : Bonjour à tous.",
                "Moi : Bonjour.",
                "Autres : On commence ?"
            ]
        );
        assert_eq!(project.segments[1].start, 4_000);
        assert_eq!(project.segments[1].end, 6_000);
        assert!(project.title.starts_with("Réunion du "));
        assert_eq!(project.language, "fr");
        let meeting = project.meeting.as_ref().unwrap();
        assert_eq!(meeting.start, started);
        assert_eq!(meeting.template, "equipe");
        assert_eq!(project.audio_duration, Some(10.0));

        // The Mac app reads what is written.
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(json["reunion"]["debut"], "2026-11-27T09:00:00Z");
        assert_eq!(json["segments"][0]["debut"], 1_000);
        assert_eq!(json["segments"][0]["favori"], false);
    }

    #[test]
    fn a_given_title_is_kept_and_a_lone_track_has_no_prefix() {
        let project = build_project(
            &MeetingFacts {
                title: "  Point produit ",
                started: Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap(),
                source: None,
                template: "inconnu",
                processing_secs: 1.0,
            },
            Transcribed {
                tracks: vec![track_from_spans("Autres", &[span(0.0, 1.0, "Bonjour.")])],
                language: "fr".into(),
                audio_secs: 1.0,
                voices_problem: None,
            },
        );
        assert_eq!(project.title, "Point produit");
        assert_eq!(project.segments[0].text, "Bonjour.");
        assert_eq!(project.meeting.unwrap().template, "decisions");
    }

    #[test]
    fn a_reasoning_block_is_not_part_of_the_answer() {
        assert_eq!(without_thinking("<think>hmm</think>\n\nEn bref"), "En bref");
        assert_eq!(without_thinking("  En bref  "), "En bref");
        assert_eq!(
            without_thinking("<think>jamais fermé"),
            "<think>jamais fermé"
        );
    }

    /// Answers each request with the next of `replies`, as an OpenAI-style
    /// service would, and gives back what it was asked.
    fn fake_text_service(
        replies: Vec<&'static str>,
    ) -> (String, std::thread::JoinHandle<Vec<serde_json::Value>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for reply in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse().unwrap();
                        }
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                asked.push(serde_json::from_slice(&body).unwrap());
                let answer = serde_json::json!({
                    "choices": [{"message": {"role": "assistant", "content": reply}}]
                })
                .to_string();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    answer.len(),
                    answer
                )
                .unwrap();
            }
            asked
        });
        (url, served)
    }

    /// `api::text_model::ask` on these settings, the local source refused.
    fn ask_remote(
        settings: &AppSettings,
        instructions: &str,
        text: &str,
    ) -> Result<String, String> {
        crate::api::text_model::ask_with(settings, instructions, text, |_, _| {
            panic!("the remote source is chosen")
        })
        .map_err(|e| e.message)
    }

    #[test]
    fn a_text_service_writes_the_summary_the_actions_and_the_name() {
        let (url, served) = fake_text_service(vec![
            "<think>court</think>En bref\nLe devis part lundi.\n\nActions\n- Camille : envoyer le devis (lundi)\n- Louis : relire la maquette",
            "Devis du site",
        ]);
        let mut settings = AppSettings::default();
        settings.murmur.text_model.source = crate::api::text_model::TextModelSource::Remote;
        settings.post_process_provider_id = "custom".into();
        settings
            .post_process_providers
            .iter_mut()
            .find(|provider| provider.id == "custom")
            .expect("the custom provider ships with the app")
            .base_url = url;
        settings
            .post_process_models
            .insert("custom".into(), "any".into());

        let created = Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let mut project = Project::new("Réunion du 27 novembre", "fr", created);
        project.segments = vec![
            Segment::new("Moi : On envoie le devis lundi.", 0, 4),
            Segment::new("Autres : Je relis la maquette avant.", 4, 8),
        ];

        let mut steps = Vec::new();
        summarize_with(
            &settings,
            &mut project,
            Template::Decisions,
            true,
            |step, total| steps.push((step, total)),
            |instructions, text| ask_remote(&settings, instructions, text),
        )
        .unwrap();

        let asked = served.join().unwrap();
        assert_eq!(
            asked.len(),
            2,
            "one request for the report, one for the name"
        );
        let sent = asked[0].to_string();
        assert!(
            sent.contains("On envoie le devis lundi."),
            "the transcript is sent"
        );
        assert_eq!(asked[0]["messages"][0]["role"], "system");
        assert_eq!(project.title, "Devis du site");
        let report = project.summary.as_deref().unwrap();
        assert!(
            report.starts_with("En bref"),
            "the reasoning is dropped: {report}"
        );
        let actions: Vec<&str> = project
            .meeting
            .as_ref()
            .unwrap()
            .actions
            .iter()
            .map(|action| action.text.as_str())
            .collect();
        assert_eq!(
            actions,
            [
                "Camille : envoyer le devis (lundi)",
                "Louis : relire la maquette"
            ]
        );
        assert_eq!(project.meeting.as_ref().unwrap().template, "decisions");
        assert!(steps.is_empty(), "a short meeting is one request, no steps");
    }

    #[test]
    fn no_text_model_is_an_error_not_an_empty_summary() {
        let mut settings = AppSettings::default();
        settings.murmur.text_model.source = crate::api::text_model::TextModelSource::Remote;
        settings.post_process_models.clear();
        let mut project = Project::new("Sans modèle", "fr", Utc::now());
        let result = summarize_with(
            &settings,
            &mut project,
            Template::General,
            false,
            |_, _| {},
            |instructions, text| ask_remote(&settings, instructions, text),
        );
        assert!(result.is_err());
        assert!(project.summary.is_none());
    }

    #[test]
    fn the_own_instructions_reach_the_perso_template() {
        let mut settings = AppSettings::default();
        settings.murmur.meeting.summary_instructions = "trois lignes, ton neutre".into();
        let mut project = Project::new("Point", "fr", Utc::now());
        project.segments = vec![Segment::new("Moi : On avance.", 0, 4)];
        let sent = std::cell::RefCell::new(Vec::new());
        summarize_with(
            &settings,
            &mut project,
            Template::Custom,
            false,
            |_, _| {},
            |instructions, _| {
                sent.borrow_mut().push(instructions.to_string());
                Ok("Fait.".into())
            },
        )
        .unwrap();
        assert!(sent.borrow()[0].contains("trois lignes, ton neutre"));
    }
}
