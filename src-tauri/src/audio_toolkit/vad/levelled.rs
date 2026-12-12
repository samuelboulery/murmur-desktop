use super::{gain_for_peak, VadFrame, VoiceActivityDetector};
use anyhow::Result;

/// A microphone whose voice peaks under this is quiet enough to be raised.
const QUIET_PEAK: f32 = 0.1;

/// klythi: scores a quiet microphone at a normal level. On a microphone whose
/// voice peaks at a few percent, the detector misses short, soft sentences;
/// raised to a normal level, it hears them.
///
/// The level is the loudest frame the detector called voice in the recording
/// before: noise never sets it, and the first recording on a microphone is
/// scored as it is. Setting the level while recording was tried and kept
/// 19 s of a recording that holds 12 s of voice: the soft first frame gave a
/// gain that turned the room's noise into speech. A microphone at a normal
/// level is left alone. Only the scoring is amplified: the frame kept is the
/// one that came in.
// ponytail: one loud frame called voice (a cough, a click) switches the gain
// off until the recording after next. Keep a high percentile if that shows.
pub struct LevelledVad {
    inner: Box<dyn VoiceActivityDetector>,
    /// The voice's peak in the last recording that had one.
    remembered: Option<f32>,
    /// The voice's peak so far in this recording.
    heard: f32,
    scaled: Vec<f32>,
}

impl LevelledVad {
    pub fn new(inner: Box<dyn VoiceActivityDetector>) -> Self {
        Self {
            inner,
            remembered: None,
            heard: 0.0,
            scaled: Vec::new(),
        }
    }

    fn gain(&self) -> f32 {
        // A voice louder than remembered turns the gain down at once.
        match self.remembered.map(|level| level.max(self.heard)) {
            Some(level) if level < QUIET_PEAK => gain_for_peak(level),
            _ => 1.0,
        }
    }
}

impl VoiceActivityDetector for LevelledVad {
    fn push_frame<'a>(&'a mut self, frame: &'a [f32]) -> Result<VadFrame<'a>> {
        let gain = self.gain();
        self.scaled.clear();
        self.scaled
            .extend(frame.iter().map(|sample| (sample * gain).clamp(-1.0, 1.0)));
        if !self.inner.is_voice(&self.scaled)? {
            return Ok(VadFrame::Noise);
        }
        self.heard = frame.iter().fold(self.heard, |max, s| max.max(s.abs()));
        Ok(VadFrame::Speech(frame))
    }

    fn frame_samples(&self) -> usize {
        self.inner.frame_samples()
    }

    fn reset(&mut self) {
        if self.heard > 0.0 {
            self.remembered = Some(self.heard);
            self.heard = 0.0;
            log::debug!(
                "The voice peaked at {:.1} % in the last recording: the next is scored at {:.1} times its level",
                100.0 * self.remembered.unwrap_or_default(),
                self.gain()
            );
        }
        self.inner.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Calls a frame voice when its peak reaches 0.04, and records the peaks
    /// it was shown.
    struct LoudIsVoice(Arc<Mutex<Vec<f32>>>);

    impl VoiceActivityDetector for LoudIsVoice {
        fn push_frame<'a>(&'a mut self, frame: &'a [f32]) -> Result<VadFrame<'a>> {
            let peak = frame.iter().fold(0.0f32, |max, s| max.max(s.abs()));
            self.0.lock().unwrap().push(peak);
            Ok(if peak >= 0.04 {
                VadFrame::Speech(frame)
            } else {
                VadFrame::Noise
            })
        }
        fn frame_samples(&self) -> usize {
            4
        }
    }

    fn levelled() -> (LevelledVad, Arc<Mutex<Vec<f32>>>) {
        let shown = Arc::new(Mutex::new(Vec::new()));
        (
            LevelledVad::new(Box::new(LoudIsVoice(Arc::clone(&shown)))),
            shown,
        )
    }

    fn shown(peaks: &Arc<Mutex<Vec<f32>>>) -> Vec<f32> {
        // Rounded: a gain of 10 on 0.02 is not exactly 0.2 in f32.
        let peaks = peaks.lock().unwrap();
        peaks
            .iter()
            .map(|p| (p * 1000.0).round() / 1000.0)
            .collect()
    }

    #[test]
    fn a_soft_sentence_is_heard_once_a_recording_set_the_level() {
        let (mut vad, peaks) = levelled();
        let soft = [0.02f32; 4];
        // The first recording is scored as it is: the soft frame is missed.
        assert!(vad.is_voice(&[0.05; 4]).unwrap());
        assert!(!vad.is_voice(&soft).unwrap());
        vad.reset();
        // The voice peaked at 0.05: the next recording is raised 10 times,
        // and the frame kept is the one that came in.
        match vad.push_frame(&soft).unwrap() {
            VadFrame::Speech(kept) => assert_eq!(kept, soft),
            VadFrame::Noise => panic!("the soft frame is a voice once raised"),
        }
        assert_eq!(shown(&peaks), [0.05, 0.02, 0.2]);
    }

    #[test]
    fn noise_alone_never_raises_the_gain() {
        let (mut vad, peaks) = levelled();
        for _ in 0..3 {
            assert!(!vad.is_voice(&[0.004; 4]).unwrap());
        }
        vad.reset();
        assert!(!vad.is_voice(&[0.004; 4]).unwrap());
        assert_eq!(shown(&peaks), [0.004; 4]);
    }

    #[test]
    fn a_microphone_at_a_normal_level_is_left_alone() {
        let (mut vad, peaks) = levelled();
        assert!(vad.is_voice(&[0.25; 4]).unwrap());
        vad.reset();
        assert!(!vad.is_voice(&[0.02; 4]).unwrap());
        assert_eq!(shown(&peaks), [0.25, 0.02]);
    }

    #[test]
    fn a_louder_microphone_turns_the_gain_down_at_once() {
        let (mut vad, peaks) = levelled();
        assert!(vad.is_voice(&[0.05; 4]).unwrap());
        vad.reset();
        // Shown clipped at 1.0 with the old gain, then at its own level.
        assert!(vad.is_voice(&[0.8; 4]).unwrap());
        assert!(vad.is_voice(&[0.8; 4]).unwrap());
        assert_eq!(shown(&peaks), [0.05, 1.0, 0.8]);
    }
}
