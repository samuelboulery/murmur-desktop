//! murmur: records a meeting as two tracks, as the Mac app does: "Autres",
//! what the computer plays (WASAPI loopback of the default output), and
//! "Moi", the microphone. Each track is a 16 kHz mono WAV written as the audio
//! arrives, and both stay on one clock: a hole in a track is filled with
//! silence, so a segment's time means the same thing in both files.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use hound::{SampleFormat as WavFormat, WavSpec, WavWriter};
use log::{debug, info, warn};
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::{self, SampleFormat};

use crate::audio_toolkit::audio::Resampled;
use crate::audio_toolkit::constants::WHISPER_SAMPLE_RATE;
use crate::audio_toolkit::get_cpal_host;

/// The other participants: everything the computer plays.
pub const OTHERS: &str = "Autres";
/// The user's own voice.
pub const ME: &str = "Moi";

/// A hole shorter than this is jitter between two deliveries, not lost time.
const GAP_SECONDS: f64 = 0.2;
/// The WAV header is rewritten this often, so a crash loses a few seconds.
const FLUSH_SAMPLES: usize = 5 * WHISPER_SAMPLE_RATE as usize;
/// How long a track may take to open before the recording starts without it.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Wait before opening a failed device again; doubles up to the maximum.
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(8);

/// One track's file, kept on the recording's clock.
struct TrackFile {
    writer: WavWriter<BufWriter<File>>,
    resampler: Resampled,
    rate: u32,
    /// Seconds of audio handed to the resampler so far, silence included.
    position: f64,
    since_flush: usize,
    written: u64,
}

impl TrackFile {
    fn create(path: &Path, rate: u32) -> Result<Self> {
        let spec = WavSpec {
            channels: 1,
            sample_rate: WHISPER_SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: WavFormat::Int,
        };
        let writer = WavWriter::create(path, spec)
            .with_context(|| format!("Failed to create {}", path.display()))?;
        Ok(Self {
            writer,
            resampler: Resampled::new(rate)?,
            rate,
            position: 0.0,
            since_flush: 0,
            written: 0,
        })
    }

    /// The device changed its rate (another output became the default).
    fn set_rate(&mut self, rate: u32) -> Result<()> {
        if rate != self.rate {
            self.resampler = Resampled::new(rate)?;
            self.rate = rate;
        }
        Ok(())
    }

    /// Adds a block of mono audio whose last frame was captured `elapsed`
    /// after the recording began. Time the device delivered nothing for (a
    /// loopback while nothing plays, a stalled or reopened stream) becomes
    /// silence first.
    fn push(&mut self, mono: &[f32], elapsed: Duration) -> Result<()> {
        let start = elapsed.as_secs_f64() - mono.len() as f64 / self.rate as f64;
        self.fill_until(start)?;
        self.write(mono)
    }

    /// Silence up to `until` seconds, when more than jitter is missing.
    fn fill_until(&mut self, until: f64) -> Result<()> {
        if until - self.position > GAP_SECONDS {
            self.silence(until - self.position)?;
        }
        Ok(())
    }

    fn silence(&mut self, seconds: f64) -> Result<()> {
        let mut left = (seconds.max(0.0) * self.rate as f64) as usize;
        let block = vec![0.0f32; self.rate as usize];
        while left > 0 {
            let n = left.min(block.len());
            self.write(&block[..n])?;
            left -= n;
        }
        Ok(())
    }

    fn write(&mut self, mono: &[f32]) -> Result<()> {
        self.position += mono.len() as f64 / self.rate as f64;
        self.resampler.push(mono.iter().copied())?;
        let out = self.resampler.take();
        for sample in &out {
            self.writer
                .write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        self.written += out.len() as u64;
        self.since_flush += out.len();
        if self.since_flush >= FLUSH_SAMPLES {
            self.writer.flush()?;
            self.since_flush = 0;
        }
        Ok(())
    }

    /// Pads the track to the recording's length and closes the file. Returns
    /// the 16 kHz samples written.
    fn finish(mut self, elapsed: Duration) -> Result<u64> {
        self.silence(elapsed.as_secs_f64() - self.position)?;
        self.writer.finalize()?;
        Ok(self.written)
    }
}

/// What the interface shows of a track while it records.
#[derive(Default)]
pub struct TrackMeter {
    /// Loudest sample since the last read, as `f32` bits.
    peak: AtomicU32,
    /// Whether anything but silence ever came.
    heard: AtomicBool,
    /// The device's last error, until it delivers audio again.
    problem: Mutex<Option<String>>,
}

impl TrackMeter {
    fn note(&self, mono: &[f32]) {
        let peak = mono.iter().fold(0.0f32, |max, s| max.max(s.abs()));
        if peak > 0.0 {
            self.heard.store(true, Ordering::Relaxed);
        }
        let _ = self
            .peak
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |bits| {
                (peak > f32::from_bits(bits)).then(|| peak.to_bits())
            });
    }

    fn set_problem(&self, problem: Option<String>) {
        *self.problem.lock().unwrap_or_else(|e| e.into_inner()) = problem;
    }

    /// The loudest sample since the last call, 0 to 1.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed)).min(1.0)
    }

    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    pub fn problem(&self) -> Option<String> {
        self.problem
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Averages interleaved frames to mono.
fn downmix<T: Copy>(data: &[T], channels: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
    data.chunks_exact(channels.max(1))
        .map(|frame| frame.iter().map(|&s| to_f32(s)).sum::<f32>() / frame.len() as f32)
        .collect()
}

type Block = (Vec<f32>, Instant);

/// Opens `label`'s device and starts it. The stream must stay on the thread
/// that made it.
fn open_stream(
    label: &'static str,
    microphone: Option<&str>,
    blocks: mpsc::Sender<Block>,
    failed: Arc<AtomicBool>,
) -> Result<(cpal::Stream, u32)> {
    let host = get_cpal_host();
    let (device, supported) = if label == OTHERS {
        // An input stream on an output device is WASAPI's loopback.
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow!("No audio output to record"))?;
        let supported = device.default_output_config()?;
        (device, supported)
    } else {
        let named = microphone.and_then(|name| {
            host.input_devices().ok()?.find(|device| {
                device
                    .description()
                    .is_ok_and(|description| description.name() == name)
            })
        });
        let device = named
            .or_else(|| host.default_input_device())
            .ok_or_else(|| anyhow!("No microphone"))?;
        let supported = device.default_input_config()?;
        (device, supported)
    };
    let channels = supported.channels() as usize;
    let rate = supported.sample_rate();
    let format = supported.sample_format();
    if !matches!(
        format,
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16
    ) {
        bail!("Unsupported sample format {format:?} for {label}");
    }
    let stream = device.build_input_stream_raw(
        supported.config(),
        format,
        move |data, _| {
            let mono = match data.sample_format() {
                SampleFormat::F32 => data
                    .as_slice::<f32>()
                    .map(|samples| downmix(samples, channels, |s| s)),
                SampleFormat::I16 => data
                    .as_slice::<i16>()
                    .map(|samples| downmix(samples, channels, |s| s as f32 / 32_768.0)),
                SampleFormat::I32 => data
                    .as_slice::<i32>()
                    .map(|samples| downmix(samples, channels, |s| s as f32 / 2_147_483_648.0)),
                SampleFormat::U16 => data.as_slice::<u16>().map(|samples| {
                    downmix(samples, channels, |s| (s as f32 - 32_768.0) / 32_768.0)
                }),
                _ => None,
            };
            if let Some(mono) = mono {
                // The receiver is gone once the track has stopped.
                let _ = blocks.send((mono, Instant::now()));
            }
        },
        {
            let failed = Arc::clone(&failed);
            move |e: cpal::Error| {
                if ends_stream(e.kind()) {
                    warn!("Meeting track {label}: {e}");
                    failed.store(true, Ordering::Release);
                } else {
                    debug!("Meeting track {label}: {e}");
                }
            }
        },
        None,
    )?;
    stream.play()?;
    Ok((stream, rate))
}

/// Whether an error reported on a running stream means it stopped. A late
/// buffer, a new default device the stream followed and a refused realtime
/// priority leave it running: WASAPI's loopback reports a late buffer each
/// time the sound starts or pauses.
fn ends_stream(kind: cpal::ErrorKind) -> bool {
    !matches!(
        kind,
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}

/// Records one track until `stop`, reopening its device when it fails.
/// Reports the first open on `opened`. Returns the samples written.
fn run_track(
    label: &'static str,
    path: PathBuf,
    microphone: Option<String>,
    began: Instant,
    stop: Arc<AtomicBool>,
    meter: Arc<TrackMeter>,
    opened: mpsc::Sender<Result<()>>,
) -> Result<u64> {
    let (sender, blocks) = mpsc::channel::<Block>();
    let failed = Arc::new(AtomicBool::new(false));
    let mut opened = Some(opened);
    let mut file: Option<TrackFile> = None;
    let mut retry = RETRY;

    while !stop.load(Ordering::Acquire) {
        failed.store(false, Ordering::Release);
        let stream = match open_stream(
            label,
            microphone.as_deref(),
            sender.clone(),
            Arc::clone(&failed),
        ) {
            Ok((stream, rate)) => {
                match file.as_mut() {
                    Some(file) => file.set_rate(rate)?,
                    None => file = Some(TrackFile::create(&path, rate)?),
                }
                info!("Meeting track {label} opened at {rate} Hz");
                meter.set_problem(None);
                if let Some(opened) = opened.take() {
                    let _ = opened.send(Ok(()));
                }
                stream
            }
            Err(e) => {
                // The first open decides whether the track exists at all.
                if let Some(opened) = opened.take() {
                    let _ = opened.send(Err(e));
                    return Ok(0);
                }
                warn!("Meeting track {label} could not reopen: {e:#}");
                meter.set_problem(Some(e.to_string()));
                thread::sleep(retry);
                retry = (retry * 2).min(RETRY_MAX);
                continue;
            }
        };
        let track = file.as_mut().expect("the file exists once a stream opened");
        let opened_at = Instant::now();
        while !stop.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) {
            if let Ok((mono, at)) = blocks.recv_timeout(Duration::from_millis(100)) {
                meter.note(&mono);
                track.push(&mono, at.duration_since(began))?;
            }
        }
        drop(stream);
        if failed.load(Ordering::Acquire) {
            meter.set_problem(Some("the device stopped".into()));
            // A device that fails as soon as it opens is not reopened in a loop.
            if opened_at.elapsed() > RETRY_MAX {
                retry = RETRY;
            }
            thread::sleep(retry);
            retry = (retry * 2).min(RETRY_MAX);
        }
    }

    let Some(mut file) = file else {
        return Ok(0);
    };
    // What the device delivered before the stream closed.
    while let Ok((mono, at)) = blocks.try_recv() {
        file.push(&mono, at.duration_since(began))?;
    }
    file.finish(began.elapsed())
}

/// A meeting being recorded.
pub struct Recording {
    dir: PathBuf,
    began: Instant,
    started_at: chrono::DateTime<chrono::Local>,
    stop: Arc<AtomicBool>,
    tracks: Vec<LiveTrack>,
}

struct LiveTrack {
    label: &'static str,
    path: PathBuf,
    meter: Arc<TrackMeter>,
    thread: JoinHandle<Result<u64>>,
}

/// A track of a finished recording.
#[derive(Debug, Clone)]
pub struct RecordedTrack {
    pub label: &'static str,
    pub path: PathBuf,
}

/// A recording once stopped: its folder and the tracks that hold audio.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub dir: PathBuf,
    pub started_at: chrono::DateTime<chrono::Local>,
    /// "Autres" first, as the Mac app orders them.
    pub tracks: Vec<RecordedTrack>,
}

/// `root/<stamp>/<track>/<stamp>.wav`, the Mac app's layout.
pub fn track_path(root: &Path, stamp: &str, label: &str) -> PathBuf {
    root.join(stamp)
        .join(label.to_lowercase())
        .join(format!("{stamp}.wav"))
}

impl Recording {
    /// Starts both tracks under `root`. A track whose device can't open is
    /// left out and named in the returned list; with no track at all, the
    /// recording fails.
    pub fn start(root: &Path, microphone: Option<String>) -> Result<(Self, Vec<String>)> {
        Self::start_tracks(root, microphone, &[OTHERS, ME])
    }

    /// Starts only the tracks in `labels`.
    pub fn start_tracks(
        root: &Path,
        microphone: Option<String>,
        labels: &[&'static str],
    ) -> Result<(Self, Vec<String>)> {
        let started_at = chrono::Local::now();
        let stamp = started_at.format("%Y-%m-%d_%H-%M-%S").to_string();
        let began = Instant::now();
        let stop = Arc::new(AtomicBool::new(false));
        let mut tracks = Vec::new();
        let mut missing = Vec::new();
        let mut pending = Vec::new();
        for &label in labels {
            let path = track_path(root, &stamp, label);
            std::fs::create_dir_all(path.parent().expect("a track path has a parent"))?;
            let meter = Arc::new(TrackMeter::default());
            let (opened, is_open) = mpsc::channel();
            let thread = thread::Builder::new()
                .name(format!("meeting-{}", label.to_lowercase()))
                .spawn({
                    let (path, stop, meter) = (path.clone(), Arc::clone(&stop), Arc::clone(&meter));
                    let microphone = microphone.clone();
                    move || run_track(label, path, microphone, began, stop, meter, opened)
                })?;
            pending.push((
                LiveTrack {
                    label,
                    path,
                    meter,
                    thread,
                },
                is_open,
            ));
        }
        for (track, is_open) in pending {
            match is_open.recv_timeout(OPEN_TIMEOUT) {
                Ok(Ok(())) => tracks.push(track),
                Ok(Err(e)) => {
                    warn!("Meeting track {} is left out: {e:#}", track.label);
                    missing.push(format!("{}: {e}", track.label));
                }
                Err(_) => {
                    warn!("Meeting track {} did not open in time", track.label);
                    missing.push(format!("{}: the device did not answer", track.label));
                }
            }
        }
        let recording = Self {
            dir: root.join(&stamp),
            began,
            started_at,
            stop,
            tracks,
        };
        if recording.tracks.is_empty() {
            let _ = recording.stop();
            bail!("No audio device could be recorded ({})", missing.join("; "));
        }
        Ok((recording, missing))
    }

    pub fn elapsed(&self) -> Duration {
        self.began.elapsed()
    }

    /// The recording's folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn started_at(&self) -> chrono::DateTime<chrono::Local> {
        self.started_at
    }

    /// The file of each track that opened.
    pub fn track_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.tracks.iter().map(|track| track.path.clone())
    }

    /// Each track's label and meter.
    pub fn meters(&self) -> impl Iterator<Item = (&'static str, &TrackMeter)> {
        self.tracks
            .iter()
            .map(|track| (track.label, track.meter.as_ref()))
    }

    /// Stops every track and closes its file. A track that never wrote
    /// audio is removed, as on the Mac.
    pub fn stop(self) -> Result<Recorded> {
        self.stop.store(true, Ordering::Release);
        let mut tracks = Vec::new();
        for track in self.tracks {
            let written = match track.thread.join() {
                Ok(Ok(written)) => written,
                Ok(Err(e)) => {
                    warn!("Meeting track {} ended with an error: {e:#}", track.label);
                    0
                }
                Err(_) => {
                    warn!("Meeting track {} panicked", track.label);
                    0
                }
            };
            if written == 0 {
                let _ = std::fs::remove_file(&track.path);
                continue;
            }
            info!(
                "Meeting track {}: {:.1}s written",
                track.label,
                written as f64 / WHISPER_SAMPLE_RATE as f64
            );
            tracks.push(RecordedTrack {
                label: track.label,
                path: track.path,
            });
        }
        Ok(Recorded {
            dir: self.dir,
            started_at: self.started_at,
            tracks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_toolkit::read_wav_samples;

    #[test]
    fn a_hole_in_a_track_becomes_silence_so_tracks_stay_aligned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autres.wav");
        let rate = 48_000;
        let mut file = TrackFile::create(&path, rate).unwrap();
        let tone = vec![0.5f32; rate as usize];
        // One second of sound, nothing for three seconds, one second of sound.
        file.push(&tone, Duration::from_secs(1)).unwrap();
        file.push(&tone, Duration::from_secs(5)).unwrap();
        file.finish(Duration::from_secs(8)).unwrap();

        let samples = read_wav_samples(&path).unwrap();
        let second = WHISPER_SAMPLE_RATE as usize;
        let seconds = samples.len() as f64 / second as f64;
        assert!((seconds - 8.0).abs() < 0.3, "8 s recorded, got {seconds}");
        let loud = |from: f64, to: f64| {
            let range = (from * second as f64) as usize..(to * second as f64) as usize;
            samples[range].iter().all(|s| s.abs() > 0.4)
        };
        let quiet = |from: f64, to: f64| {
            let range = (from * second as f64) as usize..(to * second as f64) as usize;
            samples[range].iter().all(|s| s.abs() < 0.01)
        };
        assert!(loud(0.1, 0.9), "the first second is sound");
        assert!(quiet(1.1, 3.9), "the hole is silence");
        assert!(
            loud(4.1, 4.9),
            "the sound after the hole is at its own time"
        );
        assert!(
            quiet(5.2, 7.8),
            "the end is padded to the recording's length"
        );
    }

    #[test]
    fn jitter_between_two_blocks_adds_no_silence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("moi.wav");
        let mut file = TrackFile::create(&path, 16_000).unwrap();
        let block = vec![0.5f32; 1_600];
        for i in 1..=10u64 {
            // Each block arrives 50 ms late.
            file.push(&block, Duration::from_millis(i * 100 + 50))
                .unwrap();
        }
        // Only the 50 ms up to the stop are added.
        let written = file.finish(Duration::from_millis(1_050)).unwrap();
        assert_eq!(written, 16_800);
    }

    #[test]
    fn frames_are_averaged_to_mono() {
        assert_eq!(downmix(&[1.0f32, 0.0, 0.5, 0.5], 2, |s| s), vec![0.5, 0.5]);
    }

    #[test]
    fn tracks_follow_the_mac_layout() {
        let path = track_path(Path::new("root"), "2026-11-27_10-00-00", OTHERS);
        assert_eq!(
            path,
            Path::new("root/2026-11-27_10-00-00/autres/2026-11-27_10-00-00.wav")
        );
    }

    #[test]
    fn a_late_buffer_does_not_end_the_stream_but_a_lost_device_does() {
        assert!(!ends_stream(cpal::ErrorKind::Xrun));
        assert!(!ends_stream(cpal::ErrorKind::DeviceChanged));
        assert!(ends_stream(cpal::ErrorKind::DeviceNotAvailable));
        assert!(ends_stream(cpal::ErrorKind::StreamInvalidated));
    }
}
