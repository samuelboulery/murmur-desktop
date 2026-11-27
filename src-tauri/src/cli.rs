use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug, Clone, Default)]
#[command(name = "murmur", about = "murmur - Speech to Text")]
pub struct CliArgs {
    /// Start with the main window hidden
    #[arg(long)]
    pub start_hidden: bool,

    /// Disable the system tray icon
    #[arg(long)]
    pub no_tray: bool,

    /// Toggle transcription on/off (sent to running instance)
    #[arg(long)]
    pub toggle_transcription: bool,

    /// Toggle transcription with post-processing on/off (sent to running instance)
    #[arg(long)]
    pub toggle_post_process: bool,

    /// Cancel the current operation (sent to running instance)
    #[arg(long)]
    pub cancel: bool,

    /// Enable debug mode with verbose logging
    #[arg(long)]
    pub debug: bool,

    /// Transcribe this WAV (16 kHz mono) headlessly and exit. Runs the same
    /// batch transcription path as the app — no mic, no silence removal, no
    /// download (the model must already be installed). Long audio is still
    /// chunked at pauses, as in the app.
    #[arg(short = 'f', long, value_name = "WAV")]
    pub transcribe_file: Option<PathBuf>,

    /// Model id to load for --transcribe-file (default: the selected model).
    #[arg(long)]
    pub model: Option<String>,

    /// Hard-select the compute device for --transcribe-file by its registry
    /// index (see --list-devices). Omit to use the persisted accelerator
    /// setting. transcribe-cpp (whisper-family) models only.
    #[arg(long, value_name = "N")]
    pub device_index: Option<usize>,

    /// List the transcribe-cpp compute devices (with indices) and exit.
    #[arg(long)]
    pub list_devices: bool,

    /// List the available models (with ids) and exit. Pass an id to --model.
    /// Honors --json for machine-readable output.
    #[arg(long)]
    pub list_models: bool,

    /// Repeat the transcription N times (best_ms reports the fastest run).
    #[arg(long, value_name = "N")]
    pub repeat: Option<usize>,

    /// murmur: transcribe the recording in this folder (`autres/*.wav`,
    /// `moi/*.wav`) headlessly, save it to the meeting library and exit.
    #[arg(long, value_name = "DIR")]
    pub process_meeting: Option<PathBuf>,

    /// murmur: record both meeting tracks for this many seconds (under
    /// --meeting-root, or a temporary folder), print what each track holds
    /// and exit.
    #[arg(long, value_name = "SECONDS")]
    pub record_meeting: Option<u64>,

    /// murmur: where --record-meeting writes its recording.
    #[arg(long, value_name = "DIR")]
    pub meeting_root: Option<PathBuf>,

    /// murmur: with --record-meeting, record the computer's sound only and
    /// leave the microphone closed.
    #[arg(long)]
    pub skip_microphone: bool,

    /// murmur: start the bundled text engine with this GGUF (default: the
    /// chosen local model), ask one fixed question, print one JSON object
    /// (variant, load and answer times) and exit.
    #[arg(long, value_name = "GGUF", num_args = 0..=1)]
    pub text_model_check: Option<Option<PathBuf>>,

    /// murmur: print as JSON what the system seams answer (microphone users,
    /// foreground app, number of running apps, length of the selected text)
    /// and exit. Opens no device and no window.
    #[arg(long)]
    pub platform_check: bool,

    /// Emit --transcribe-file results as JSON.
    #[arg(long)]
    pub json: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_model_check_takes_an_optional_model() {
        let parse = |args: &[&str]| CliArgs::try_parse_from(args).unwrap().text_model_check;
        assert_eq!(parse(&["murmur"]), None);
        assert_eq!(parse(&["murmur", "--text-model-check"]), Some(None));
        assert_eq!(
            parse(&["murmur", "--text-model-check", "model.gguf"]),
            Some(Some(PathBuf::from("model.gguf")))
        );
    }
}
