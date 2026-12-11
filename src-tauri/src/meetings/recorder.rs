//! murmur: records a meeting as two tracks, as the Mac app does: "Autres",
//! what the computer plays (WASAPI loopback of the default output), and
//! "Moi", the microphone. Each track is a 16 kHz mono WAV written as the audio
//! arrives, and both stay on one clock: a hole in a track is filled with
//! silence, so a segment's time means the same thing in both files.
//!
//! Pause, as on the Mac (`EtatEnregistrement.basculerPause`, `duree` in
//! VueEnregistrement.swift): the files stay open, the audio heard meanwhile is
//! written nowhere, and the clock leaves the paused time out. Unlike the Mac,
//! the microphone itself is closed during a pause and reopened on resume, so
//! a Bluetooth headset leaves its call profile. Both tracks read
//! the same `Clock`, so they stay aligned with each other and with the
//! positions of the markers and notes.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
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

/// The recording's clock: time since the start, pauses left out
/// (`EtatEnregistrement.duree`, VueEnregistrement.swift).
#[derive(Debug, Clone)]
pub struct Clock {
    began: Instant,
    /// Each pause's start and end; the last one may still run.
    pauses: Vec<(Instant, Option<Instant>)>,
}

impl Clock {
    pub fn new(began: Instant) -> Self {
        Self {
            began,
            pauses: Vec::new(),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.pauses.last().is_some_and(|(_, end)| end.is_none())
    }

    /// Starts a pause at `at`. False when one already runs.
    pub fn pause(&mut self, at: Instant) -> bool {
        if self.is_paused() {
            return false;
        }
        self.pauses.push((at.max(self.began), None));
        true
    }

    /// Ends the pause under way at `at`. False when none runs.
    pub fn resume(&mut self, at: Instant) -> bool {
        match self.pauses.last_mut() {
            Some((start, end @ None)) => {
                *end = Some(at.max(*start));
                true
            }
            _ => false,
        }
    }

    /// Recorded time at `at`, pauses left out; inside a pause, the time at
    /// which it began.
    pub fn recorded(&self, at: Instant) -> Duration {
        let paused: Duration = self
            .pauses
            .iter()
            .filter(|(start, _)| *start < at)
            .map(|(start, end)| end.unwrap_or(at).min(at).saturating_duration_since(*start))
            .sum();
        at.saturating_duration_since(self.began)
            .saturating_sub(paused)
    }

    /// Where audio captured at `at` goes in the files; `None` when the
    /// recording was paused then (`lire`: "en pause : rien d'écrit").
    pub fn position(&self, at: Instant) -> Option<Duration> {
        let paused = self
            .pauses
            .iter()
            .any(|(start, end)| *start <= at && end.is_none_or(|end| at < end));
        (!paused).then(|| self.recorded(at))
    }
}

type SharedClock = Arc<Mutex<Clock>>;

fn read_clock<T>(clock: &SharedClock, f: impl FnOnce(&Clock) -> T) -> T {
    f(&clock.lock().unwrap_or_else(|e| e.into_inner()))
}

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

/// Level of a block as the pastille shows it: its loudness from -50 dB
/// (0) to 0 dB (1) (`Capture.niveau`, Capture.swift).
pub fn level(mono: &[f32]) -> f32 {
    if mono.is_empty() {
        return 0.0;
    }
    let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
    let db = 20.0 * rms.max(1e-8).log10();
    ((db + 50.0) / 50.0).clamp(0.0, 1.0)
}

/// What the interface shows of a track while it records.
#[derive(Default)]
pub struct TrackMeter {
    /// Loudest sample since the last read, as `f32` bits.
    peak: AtomicU32,
    /// `level` of the last block written, as `f32` bits (`niveaux`).
    level: AtomicU32,
    /// Whether anything but silence ever came (`entendues`).
    heard: AtomicBool,
    /// When sound last came, in ms after the start of the recording, pauses
    /// included; 0 before any (`dernierSon`).
    last_sound_ms: AtomicU64,
    /// The device's last error, until it delivers audio again.
    problem: Mutex<Option<String>>,
}

impl TrackMeter {
    /// `mesurer` (VueEnregistrement.swift): a block above -50 dB is sound.
    fn note(&self, mono: &[f32], since_start: Duration) {
        let peak = mono.iter().fold(0.0f32, |max, s| max.max(s.abs()));
        let level = level(mono);
        self.level.store(level.to_bits(), Ordering::Relaxed);
        if level > 0.0 {
            self.heard.store(true, Ordering::Relaxed);
            self.last_sound_ms
                .fetch_max(since_start.as_millis().max(1) as u64, Ordering::Relaxed);
        }
        // `fetch_update` is `try_update` from Rust 1.100; kept for older
        // toolchains.
        #[allow(deprecated)]
        let _ = self
            .peak
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |bits| {
                (peak > f32::from_bits(bits)).then(|| peak.to_bits())
            });
    }

    /// The level of the last block, 0 to 1, without resetting anything.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// When sound last came, in ms after the start (pauses included); 0
    /// before any.
    pub fn last_sound_ms(&self) -> u64 {
        self.last_sound_ms.load(Ordering::Relaxed)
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

/// Writes a block whose last frame was captured at `at`, unless the
/// recording was paused then: in a pause nothing is written nor measured
/// (`lire`, VueEnregistrement.swift). Returns whether it was written.
fn record_block(
    track: &mut TrackFile,
    meter: &TrackMeter,
    clock: &SharedClock,
    mono: &[f32],
    at: Instant,
) -> Result<bool> {
    let (position, since_start) = read_clock(clock, |c| {
        (c.position(at), at.saturating_duration_since(c.began))
    });
    let Some(position) = position else {
        return Ok(false);
    };
    meter.note(mono, since_start);
    track.push(mono, position)?;
    Ok(true)
}

/// Whether `label`'s device is closed during a pause and reopened on resume.
/// The microphone is: an open input holds a Bluetooth headset in its call
/// profile. The computer's sound is not a microphone and stays open.
fn release_while_paused(label: &str) -> bool {
    label == ME
}

/// Records one track until `stop`, reopening its device when it fails.
/// Reports the first open on `opened`. Returns the samples written.
#[allow(clippy::too_many_arguments)]
fn run_track(
    label: &'static str,
    path: PathBuf,
    microphone: Option<String>,
    clock: SharedClock,
    stop: Arc<AtomicBool>,
    left_out: Arc<AtomicBool>,
    meter: Arc<TrackMeter>,
    opened: mpsc::Sender<Result<()>>,
) -> Result<u64> {
    let result = record_track(
        label,
        &path,
        microphone,
        clock,
        stop,
        Arc::clone(&left_out),
        Arc::clone(&meter),
        opened,
    );
    if left_out.load(Ordering::Acquire) {
        // Nobody will stop this track or read its file.
        let _ = std::fs::remove_file(&path);
        return Ok(0);
    }
    if let Err(e) = &result {
        // The screen shows it while the meeting goes on.
        meter.set_problem(Some(e.to_string()));
    }
    result
}

/// `run_track`'s work. `left_out` is set when the recording started without
/// this track because its device took too long to open: the device is then
/// released at once, so that a microphone the screen calls absent never
/// listens.
#[allow(clippy::too_many_arguments)]
fn record_track(
    label: &'static str,
    path: &Path,
    microphone: Option<String>,
    clock: SharedClock,
    stop: Arc<AtomicBool>,
    left_out: Arc<AtomicBool>,
    meter: Arc<TrackMeter>,
    opened: mpsc::Sender<Result<()>>,
) -> Result<u64> {
    let stop = move || stop.load(Ordering::Acquire) || left_out.load(Ordering::Acquire);
    let (sender, blocks) = mpsc::channel::<Block>();
    let failed = Arc::new(AtomicBool::new(false));
    let mut opened = Some(opened);
    let mut file: Option<TrackFile> = None;
    let mut retry = RETRY;

    while !stop() {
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
                    None => file = Some(TrackFile::create(path, rate)?),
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
        let release_now = || release_while_paused(label) && read_clock(&clock, Clock::is_paused);
        while !stop() && !failed.load(Ordering::Acquire) && !release_now() {
            if let Ok((mono, at)) = blocks.recv_timeout(Duration::from_millis(100)) {
                record_block(track, &meter, &clock, &mono, at)?;
            }
        }
        drop(stream);
        if release_now() && !failed.load(Ordering::Acquire) {
            info!("Meeting track {label} closed for the pause");
            while !stop() && read_clock(&clock, Clock::is_paused) {
                thread::sleep(Duration::from_millis(100));
            }
            // Reopened on resume; the hole until its first block is silence.
            continue;
        }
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
        record_block(&mut file, &meter, &clock, &mono, at)?;
    }
    file.finish(read_clock(&clock, |c| c.recorded(Instant::now())))
}

/// Samples a track's file holds, 0 when it cannot be read. The writer closes
/// the file when its thread ends, whatever the way.
fn samples_on_disk(path: &Path) -> u64 {
    hound::WavReader::open(path).map_or(0, |reader| u64::from(reader.duration()))
}

/// A meeting being recorded.
pub struct Recording {
    dir: PathBuf,
    clock: SharedClock,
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
    /// Starts both tracks under `root`, or only "Autres" without
    /// `with_microphone`. A track whose device can't open is left out and
    /// named in the returned list; with no track at all, the recording fails.
    pub fn start(
        root: &Path,
        microphone: Option<String>,
        with_microphone: bool,
    ) -> Result<(Self, Vec<String>)> {
        let labels: &[&'static str] = if with_microphone {
            &[OTHERS, ME]
        } else {
            &[OTHERS]
        };
        Self::start_tracks(root, microphone, labels)
    }

    /// Starts only the tracks in `labels`.
    pub fn start_tracks(
        root: &Path,
        microphone: Option<String>,
        labels: &[&'static str],
    ) -> Result<(Self, Vec<String>)> {
        let started_at = chrono::Local::now();
        let stamp = started_at.format("%Y-%m-%d_%H-%M-%S").to_string();
        let clock: SharedClock = Arc::new(Mutex::new(Clock::new(Instant::now())));
        let stop = Arc::new(AtomicBool::new(false));
        let mut tracks = Vec::new();
        let mut missing = Vec::new();
        let mut pending = Vec::new();
        for &label in labels {
            let path = track_path(root, &stamp, label);
            std::fs::create_dir_all(path.parent().expect("a track path has a parent"))?;
            let meter = Arc::new(TrackMeter::default());
            let left_out = Arc::new(AtomicBool::new(false));
            let (opened, is_open) = mpsc::channel();
            let thread = thread::Builder::new()
                .name(format!("meeting-{}", label.to_lowercase()))
                .spawn({
                    let (path, stop, meter) = (path.clone(), Arc::clone(&stop), Arc::clone(&meter));
                    let (microphone, clock) = (microphone.clone(), Arc::clone(&clock));
                    let left_out = Arc::clone(&left_out);
                    move || {
                        run_track(
                            label, path, microphone, clock, stop, left_out, meter, opened,
                        )
                    }
                })?;
            pending.push((
                LiveTrack {
                    label,
                    path,
                    meter,
                    thread,
                },
                is_open,
                left_out,
            ));
        }
        for (track, is_open, left_out) in pending {
            match is_open.recv_timeout(OPEN_TIMEOUT) {
                Ok(Ok(())) => tracks.push(track),
                Ok(Err(e)) => {
                    warn!("Meeting track {} is left out: {e:#}", track.label);
                    missing.push(format!("{}: {e}", track.label));
                }
                Err(_) => {
                    // Its thread may still be opening the device: told to
                    // let go, or a slow headset would be recorded to the end
                    // of a meeting that says it has no microphone.
                    left_out.store(true, Ordering::Release);
                    warn!("Meeting track {} did not open in time", track.label);
                    missing.push(format!("{}: the device did not answer", track.label));
                }
            }
        }
        let recording = Self {
            dir: root.join(&stamp),
            clock,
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

    /// Recorded time, pauses left out.
    pub fn elapsed(&self) -> Duration {
        read_clock(&self.clock, |c| c.recorded(Instant::now()))
    }

    /// Time since the start, pauses included: the clock of
    /// `TrackMeter::last_sound_ms`.
    pub fn since_start(&self) -> Duration {
        read_clock(&self.clock, |c| c.began.elapsed())
    }

    pub fn is_paused(&self) -> bool {
        read_clock(&self.clock, Clock::is_paused)
    }

    /// Stops writing both tracks. False when already paused.
    pub fn pause(&self) -> bool {
        self.clock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pause(Instant::now())
    }

    /// Writes again. False when not paused.
    pub fn resume(&self) -> bool {
        self.clock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .resume(Instant::now())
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
                // What was written before the failure is kept: an error at
                // the fiftieth minute must not cost the forty-nine before.
                Ok(Err(e)) => {
                    warn!("Meeting track {} ended with an error: {e:#}", track.label);
                    samples_on_disk(&track.path)
                }
                Err(_) => {
                    warn!("Meeting track {} panicked", track.label);
                    samples_on_disk(&track.path)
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
    fn only_the_microphone_is_closed_during_a_pause() {
        assert!(release_while_paused(ME));
        assert!(!release_while_paused(OTHERS));
    }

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

    fn at(clock: &Clock, ms: u64) -> Instant {
        clock.began + Duration::from_millis(ms)
    }

    #[test]
    fn the_clock_leaves_pauses_out() {
        let mut clock = Clock::new(Instant::now());
        assert!(!clock.resume(at(&clock, 500)), "nothing to resume");
        assert!(clock.pause(at(&clock, 2_000)));
        assert!(!clock.pause(at(&clock, 2_500)), "already paused");
        assert!(clock.is_paused());
        // Inside the pause the clock stands still.
        assert_eq!(clock.recorded(at(&clock, 3_000)), Duration::from_secs(2));
        assert_eq!(clock.position(at(&clock, 3_000)), None);
        assert!(clock.resume(at(&clock, 4_000)));
        assert_eq!(clock.recorded(at(&clock, 5_000)), Duration::from_secs(3));
        assert_eq!(
            clock.position(at(&clock, 1_000)),
            Some(Duration::from_secs(1)),
            "a block captured before the pause, read after it, keeps its time"
        );
        assert!(clock.pause(at(&clock, 6_000)) && clock.resume(at(&clock, 7_000)));
        assert_eq!(clock.recorded(at(&clock, 10_000)), Duration::from_secs(7));
    }

    #[test]
    fn a_pause_keeps_both_tracks_aligned_with_the_clock() {
        let dir = tempfile::tempdir().unwrap();
        let clock: SharedClock = Arc::new(Mutex::new(Clock::new(Instant::now())));
        let began = read_clock(&clock, |c| c.began);
        let wall = |ms: u64| began + Duration::from_millis(ms);
        let (mic_meter, others_meter) = (TrackMeter::default(), TrackMeter::default());
        let mut mic = TrackFile::create(&dir.path().join("moi.wav"), 16_000).unwrap();
        let mut others = TrackFile::create(&dir.path().join("autres.wav"), 48_000).unwrap();

        // Paused from 2 s to 4 s of wall time; stopped at 8 s: 6 s recorded.
        for ms in (100..=8_000u64).step_by(100) {
            if ms == 2_000 {
                clock.lock().unwrap().pause(wall(ms));
            }
            if ms == 4_000 {
                clock.lock().unwrap().resume(wall(ms));
            }
            // The microphone delivers all along, loud from 4.5 s to 5 s.
            let loud = (4_600..=5_000).contains(&ms);
            let block = vec![if loud { 0.5 } else { 0.0 }; 1_600];
            record_block(&mut mic, &mic_meter, &clock, &block, wall(ms)).unwrap();
            // The loopback only delivers while something plays: 0 to 1 s,
            // during the pause (dropped) and 5 to 6 s.
            let plays =
                ms <= 1_000 || (2_500..=3_000).contains(&ms) || (5_100..=6_000).contains(&ms);
            if plays {
                record_block(
                    &mut others,
                    &others_meter,
                    &clock,
                    &vec![0.5; 4_800],
                    wall(ms),
                )
                .unwrap();
            }
        }
        let end = read_clock(&clock, |c| c.recorded(wall(8_000)));
        assert_eq!(end, Duration::from_secs(6));
        mic.finish(end).unwrap();
        others.finish(end).unwrap();

        let second = WHISPER_SAMPLE_RATE as f64;
        let mic = read_wav_samples(dir.path().join("moi.wav")).unwrap();
        let others = read_wav_samples(dir.path().join("autres.wav")).unwrap();
        for (name, samples) in [("moi", &mic), ("autres", &others)] {
            let seconds = samples.len() as f64 / second;
            assert!(
                (seconds - 6.0).abs() < 0.05,
                "{name}: 6 s recorded, got {seconds}"
            );
        }
        let loud = |samples: &[f32], from: f64, to: f64| {
            samples[(from * second) as usize..(to * second) as usize]
                .iter()
                .all(|s| s.abs() > 0.4)
        };
        let quiet = |samples: &[f32], from: f64, to: f64| {
            samples[(from * second) as usize..(to * second) as usize]
                .iter()
                .all(|s| s.abs() < 0.01)
        };
        // Wall 4.5 to 5 s is recorded 2.5 to 3 s; wall 5 to 6 s is 3 to 4 s.
        assert!(loud(&mic, 2.55, 2.95) && quiet(&mic, 0.1, 2.45) && quiet(&mic, 3.05, 5.9));
        assert!(loud(&others, 0.1, 0.9), "before the pause");
        assert!(
            quiet(&others, 1.1, 2.9),
            "the pause's sound is written nowhere"
        );
        assert!(
            loud(&others, 3.1, 3.9),
            "after the pause, at the same time as the clock"
        );
        assert!(quiet(&others, 4.1, 5.9));
        // A marker set at wall 5.5 s lands in what both tracks hold at 3.5 s.
        let marker = read_clock(&clock, |c| c.recorded(wall(5_500)));
        assert_eq!(marker, Duration::from_millis(3_500));
        assert!(others_meter.heard() && mic_meter.heard());
        assert!(others_meter.last_sound_ms() >= 6_000 - 100);
    }

    #[test]
    fn the_level_is_the_macs_decibel_scale() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 160]), 0.0);
        assert!((level(&[1.0; 160]) - 1.0).abs() < 1e-6);
        // -25 dB is half way.
        let half = 10f32.powf(-25.0 / 20.0);
        assert!((level(&[half; 160]) - 0.5).abs() < 1e-3);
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
