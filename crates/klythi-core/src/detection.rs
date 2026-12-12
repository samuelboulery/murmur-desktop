//! Detection of a video call, ported from `DetecteurReunion` (Reunion.swift)
//! and its use in `EtatApp` (VueApp.swift: `proposerReunion`, `proposerFin`).
//!
//! A pure state machine: the caller reads which processes hold the
//! microphone (the Mac reads the audio objects of the processes every 5 s,
//! `DetecteurReunion.lancer`; do the same here) and feeds an `Observation`
//! with its own clock reading. No clock, no system call in this module.
//!
//! Rules taken from the Mac:
//! - a call is a known video app, or a browser (Meet, Teams or Zoom on the
//!   web), holding the microphone; the first one in the list wins;
//! - it is announced once while it lasts, never during a recording; the app
//!   is forgotten when it lets go of the microphone;
//! - an unanswered proposal withdraws itself after 30 s (`dureeProposition`);
//! - while recording an app (or all the system sound), the end is proposed
//!   once that app, seen holding the microphone before, lets go of it; the
//!   recording then stops by itself 60 s later (`delaiFin`) unless the other
//!   side makes a sound (`proposerFin`);
//! - "Always" starts the next calls without a click. The Mac keeps that per
//!   calendar series (`SeriesReunion`), never per app.
//!
//! Where this differs from the Mac (asked for by the brief, the Mac has no
//! equivalent): a delay before proposing (`Config::propose_after_ms`, the Mac
//! proposes at the first reading), a debounce on release
//! (`Config::debounce_ms`, the Mac forgets at once), "Always" and "Never"
//! per app, and a call that comes back to the microphone during the stop
//! countdown also withdraws it (the Mac only listens to the other side's
//! sound). `Config::mac()` gives the Mac's timings.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Video apps (`EtatEnregistrement.appsVisio`): Mac bundle identifiers, then
/// Windows process names. Compared by `app_key`.
const VIDEO_APPS: &[&str] = &[
    "us.zoom.xos",
    "com.microsoft.teams2",
    "com.microsoft.teams",
    "net.whatsapp.whatsapp",
    "com.apple.facetime",
    "com.cisco.webexmeetingsapp",
    "com.hnc.discord",
    "com.tinyspeck.slackmacgap",
    "com.skype.skype",
    // Windows
    "zoom",
    "ms-teams",
    "teams",
    "whatsapp",
    "whatsapp.root",
    "webex",
    "ciscocollabhost",
    "discord",
    "slack",
    "skype",
];

/// Browsers (`DetecteurReunion.navigateurs`), same two spellings.
const BROWSERS: &[&str] = &[
    "com.google.chrome",
    "com.apple.safari",
    "org.mozilla.firefox",
    "com.microsoft.edgemac",
    "com.brave.browser",
    "company.thebrowser.browser",
    // Windows
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "arc",
    "opera",
    "vivaldi",
];

/// Name of an app as compared here: lowercase, no `.exe`.
pub fn app_key(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_owned()
}

/// Whether a process counts as a video call when it holds the microphone
/// (`DetecteurReunion.reunion`).
pub fn is_meeting_app(name: &str) -> bool {
    let key = app_key(name);
    VIDEO_APPS.contains(&key.as_str()) || BROWSERS.contains(&key.as_str())
}

/// Timings, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// The Mac's `detecterReunions` preference. Off: nothing is proposed,
    /// the end of a recording is still watched.
    pub enabled: bool,
    /// The microphone must be held this long before proposing.
    pub propose_after_ms: u64,
    /// A release shorter than this is ignored.
    pub debounce_ms: u64,
    /// An unanswered proposal withdraws itself (`dureeProposition`).
    pub proposal_ttl_ms: u64,
    /// Countdown before the recording stops by itself (`delaiFin`).
    pub stop_delay_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            propose_after_ms: 15_000,
            debounce_ms: 10_000,
            proposal_ttl_ms: 30_000,
            stop_delay_ms: 60_000,
        }
    }
}

impl Config {
    /// The Mac's behavior: proposal at the first reading, no debounce.
    pub fn mac() -> Self {
        Self {
            propose_after_ms: 0,
            debounce_ms: 0,
            ..Self::default()
        }
    }
}

/// One reading of the system.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Observation {
    /// Milliseconds on any clock that only moves forward.
    pub now_ms: u64,
    /// Names of the processes holding the microphone, in the order read.
    pub mic_users: Vec<String>,
    /// A meeting recording is running.
    pub recording: bool,
    /// The app being recorded; `None` while recording all the system sound.
    #[serde(default)]
    pub recorded_app: Option<String>,
    /// The other side was heard since the last reading (the Mac checks the
    /// system track during the countdown).
    #[serde(default)]
    pub other_sound: bool,
}

/// What the user answered to a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Record this call.
    Accept,
    /// Not this time: the app is not proposed again until it lets go of the
    /// microphone.
    Ignore,
    /// Record, and start by itself the next times for this app.
    Always,
    /// Never propose for this app.
    Never,
}

/// What to do now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Decision {
    Nothing,
    /// Show the proposal.
    Propose {
        app: String,
    },
    /// Start recording this app and the microphone.
    Start {
        app: String,
    },
    /// The app let go of the microphone: offer to stop. The recording stops
    /// by itself at `deadline_ms`, unless the call goes on.
    SuggestStop {
        app: String,
        deadline_ms: u64,
    },
    /// The countdown ran out: stop the recording.
    Stop {
        app: String,
    },
    /// The call goes on: withdraw the stop suggestion.
    KeepRecording,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    key: String,
    name: String,
}

/// The state machine. `Default` has the default timings and no preference.
#[derive(Debug, Clone, Default)]
pub struct Detector {
    config: Config,
    always: BTreeSet<String>,
    never: BTreeSet<String>,
    /// App held since `.1`, not yet proposed.
    candidate: Option<(Held, u64)>,
    /// App already announced (or seen during a recording): `deja`.
    seen: Option<String>,
    /// Since when the microphone is free of any call.
    absent_since: Option<u64>,
    /// Open proposal and when it withdraws itself.
    proposal: Option<(Held, u64)>,
    /// App seen holding the microphone during the recording (`tenait`).
    holding: Option<String>,
    /// Stop countdown: app name and deadline.
    stop: Option<(String, u64)>,
}

impl Detector {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    /// Restores the apps chosen "Always" and "Never" in an earlier session.
    pub fn with_preferences<A, N>(mut self, always: A, never: N) -> Self
    where
        A: IntoIterator<Item = String>,
        N: IntoIterator<Item = String>,
    {
        self.always = always.into_iter().map(|n| app_key(&n)).collect();
        self.never = never.into_iter().map(|n| app_key(&n)).collect();
        self
    }

    pub fn always(&self) -> impl Iterator<Item = &str> {
        self.always.iter().map(String::as_str)
    }

    pub fn never(&self) -> impl Iterator<Item = &str> {
        self.never.iter().map(String::as_str)
    }

    /// Forgets the choice made for an app ("Always" or "Never").
    pub fn forget(&mut self, app: &str) {
        let key = app_key(app);
        self.always.remove(&key);
        self.never.remove(&key);
    }

    /// The proposal on screen, if any.
    pub fn proposed(&self) -> Option<&str> {
        self.proposal.as_ref().map(|(held, _)| held.name.as_str())
    }

    /// The user answered the open proposal. Without one, nothing happens.
    pub fn choose(&mut self, choice: Choice) -> Decision {
        let Some((held, _)) = self.proposal.take() else {
            return Decision::Nothing;
        };
        match choice {
            Choice::Accept => Decision::Start { app: held.name },
            Choice::Ignore => Decision::Nothing,
            Choice::Always => {
                self.always.insert(held.key);
                Decision::Start { app: held.name }
            }
            Choice::Never => {
                self.never.insert(held.key);
                Decision::Nothing
            }
        }
    }

    /// The user chose to go on when the end was suggested (`continuerReunion`).
    pub fn keep_recording(&mut self) {
        self.stop = None;
    }

    /// Feeds one reading.
    pub fn observe(&mut self, obs: &Observation) -> Decision {
        let now = obs.now_ms;
        if self
            .proposal
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
        {
            self.proposal = None;
        }
        if !obs.recording {
            self.holding = None;
            self.stop = None;
            return self.watch_start(obs);
        }
        self.watch_end(obs)
    }

    /// `DetecteurReunion.reunion` and `suivant`, with the delay and the
    /// debounce on top.
    fn watch_start(&mut self, obs: &Observation) -> Decision {
        if !self.config.enabled {
            self.reset_start();
            return Decision::Nothing;
        }
        let now = obs.now_ms;
        let Some(held) = first_meeting(&obs.mic_users) else {
            let since = *self.absent_since.get_or_insert(now);
            if now.saturating_sub(since) >= self.config.debounce_ms {
                self.reset_start();
            }
            return Decision::Nothing;
        };
        self.absent_since = None;
        if self.seen.as_deref() == Some(held.key.as_str()) {
            return Decision::Nothing;
        }
        let since = match &self.candidate {
            Some((c, since)) if c.key == held.key => *since,
            _ => {
                self.candidate = Some((held.clone(), now));
                now
            }
        };
        if now.saturating_sub(since) < self.config.propose_after_ms {
            return Decision::Nothing;
        }
        self.candidate = None;
        self.seen = Some(held.key.clone());
        if self.never.contains(&held.key) {
            Decision::Nothing
        } else if self.always.contains(&held.key) {
            Decision::Start { app: held.name }
        } else {
            self.proposal = Some((held.clone(), now + self.config.proposal_ttl_ms));
            Decision::Propose { app: held.name }
        }
    }

    fn reset_start(&mut self) {
        self.candidate = None;
        self.seen = None;
        self.absent_since = None;
        self.proposal = None;
    }

    /// While recording: the app seen at the microphone is remembered as
    /// `seen` (no proposal when the recording ends while it still calls).
    /// `DetecteurReunion.fin` then `proposerFin`.
    fn watch_end(&mut self, obs: &Observation) -> Decision {
        let now = obs.now_ms;
        self.proposal = None;
        self.candidate = None;
        self.absent_since = None;
        self.seen = first_meeting(&obs.mic_users).map(|h| h.key);

        let at_mic = match &obs.recorded_app {
            Some(app) => {
                let key = app_key(app);
                obs.mic_users
                    .iter()
                    .find(|u| app_key(u) == key)
                    .map(|u| u.to_owned())
            }
            None => first_meeting(&obs.mic_users).map(|h| h.name),
        };

        if let Some((app, deadline)) = self.stop.clone() {
            if obs.other_sound || at_mic.is_some() {
                self.stop = None;
                self.holding = at_mic;
                return Decision::KeepRecording;
            }
            if now >= deadline {
                self.stop = None;
                return Decision::Stop { app };
            }
            return Decision::Nothing;
        }
        match (at_mic, self.holding.take()) {
            (Some(name), _) => {
                self.holding = Some(name);
                Decision::Nothing
            }
            (None, Some(app)) => {
                let deadline_ms = now + self.config.stop_delay_ms;
                self.stop = Some((app.clone(), deadline_ms));
                Decision::SuggestStop { app, deadline_ms }
            }
            (None, None) => Decision::Nothing,
        }
    }
}

fn first_meeting(users: &[String]) -> Option<Held> {
    users.iter().find(|u| is_meeting_app(u)).map(|u| Held {
        key: app_key(u),
        name: u.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(now_s: u64, users: &[&str]) -> Observation {
        Observation {
            now_ms: now_s * 1000,
            mic_users: users.iter().map(|u| u.to_string()).collect(),
            ..Observation::default()
        }
    }

    fn rec(now_s: u64, users: &[&str], app: Option<&str>) -> Observation {
        Observation {
            recording: true,
            recorded_app: app.map(str::to_owned),
            ..obs(now_s, users)
        }
    }

    fn propose(app: &str) -> Decision {
        Decision::Propose { app: app.into() }
    }

    #[test]
    fn which_processes_count() {
        for yes in [
            "Zoom.exe",
            "ms-teams.exe",
            "Teams.exe",
            "chrome.exe",
            "msedge.exe",
            "firefox.exe",
            "Slack.exe",
            "us.zoom.xos",
            "com.google.Chrome",
        ] {
            assert!(is_meeting_app(yes), "{yes}");
        }
        for no in ["spotify.exe", "obs64.exe", "", "zoomit.exe"] {
            assert!(!is_meeting_app(no), "{no}");
        }
    }

    #[test]
    fn call_of_ten_seconds_is_ignored() {
        let mut d = Detector::default();
        assert_eq!(d.observe(&obs(0, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(5, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(10, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(15, &[])), Decision::Nothing);
        assert_eq!(d.observe(&obs(30, &[])), Decision::Nothing);
        // A real call afterwards starts its delay from scratch.
        assert_eq!(d.observe(&obs(35, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(50, &["Zoom.exe"])), propose("Zoom.exe"));
    }

    #[test]
    fn proposed_after_the_delay_once_only() {
        let mut d = Detector::default();
        assert_eq!(
            d.observe(&obs(0, &["spotify.exe", "Zoom.exe"])),
            Decision::Nothing
        );
        assert_eq!(d.observe(&obs(10, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(15, &["Zoom.exe"])), propose("Zoom.exe"));
        assert_eq!(d.proposed(), Some("Zoom.exe"));
        assert_eq!(d.observe(&obs(20, &["Zoom.exe"])), Decision::Nothing);
        // Unanswered: withdrawn after 30 s, not proposed again.
        assert_eq!(d.observe(&obs(46, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.proposed(), None);
        assert_eq!(d.choose(Choice::Accept), Decision::Nothing);
    }

    #[test]
    fn mac_timings_propose_at_first_reading() {
        let mut d = Detector::new(Config::mac());
        assert_eq!(d.observe(&obs(0, &["chrome.exe"])), propose("chrome.exe"));
    }

    #[test]
    fn accept_starts() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Zoom.exe"]));
        d.observe(&obs(15, &["Zoom.exe"]));
        assert_eq!(
            d.choose(Choice::Accept),
            Decision::Start {
                app: "Zoom.exe".into()
            }
        );
    }

    #[test]
    fn refusal_is_remembered_until_release() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Zoom.exe"]));
        d.observe(&obs(15, &["Zoom.exe"]));
        assert_eq!(d.choose(Choice::Ignore), Decision::Nothing);
        for t in [20, 60, 600] {
            assert_eq!(d.observe(&obs(t, &["Zoom.exe"])), Decision::Nothing);
        }
        // Released for longer than the debounce: a new call is proposed.
        assert_eq!(d.observe(&obs(610, &[])), Decision::Nothing);
        assert_eq!(d.observe(&obs(625, &[])), Decision::Nothing);
        assert_eq!(d.observe(&obs(630, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(645, &["Zoom.exe"])), propose("Zoom.exe"));
    }

    #[test]
    fn short_release_does_not_restart_the_call() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Zoom.exe"]));
        d.observe(&obs(15, &["Zoom.exe"]));
        d.choose(Choice::Ignore);
        assert_eq!(d.observe(&obs(20, &[]),), Decision::Nothing);
        assert_eq!(d.observe(&obs(25, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(60, &["Zoom.exe"])), Decision::Nothing);
    }

    #[test]
    fn other_app_is_proposed_while_one_was_refused() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Zoom.exe"]));
        d.observe(&obs(15, &["Zoom.exe"]));
        d.choose(Choice::Ignore);
        assert_eq!(d.observe(&obs(20, &["chrome.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(35, &["chrome.exe"])), propose("chrome.exe"));
    }

    #[test]
    fn never_for_this_app() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Slack.exe"]));
        d.observe(&obs(15, &["Slack.exe"]));
        assert_eq!(d.choose(Choice::Never), Decision::Nothing);
        assert_eq!(d.never().collect::<Vec<_>>(), ["slack"]);
        for t in [100, 200] {
            d.observe(&obs(t, &[]));
        }
        d.observe(&obs(300, &["slack.exe"]));
        assert_eq!(d.observe(&obs(320, &["slack.exe"])), Decision::Nothing);
        assert_eq!(d.proposed(), None);
        // The other apps are still proposed.
        d.observe(&obs(400, &["Zoom.exe"]));
        assert_eq!(d.observe(&obs(415, &["Zoom.exe"])), propose("Zoom.exe"));
        d.forget("Slack.exe");
        assert_eq!(d.never().count(), 0);
    }

    #[test]
    fn always_starts_without_a_click_next_time() {
        let mut d = Detector::default();
        d.observe(&obs(0, &["Zoom.exe"]));
        d.observe(&obs(15, &["Zoom.exe"]));
        assert_eq!(
            d.choose(Choice::Always),
            Decision::Start {
                app: "Zoom.exe".into()
            }
        );
        d.observe(&obs(100, &[]));
        d.observe(&obs(120, &[]));
        d.observe(&obs(200, &["Zoom.exe"]));
        assert_eq!(
            d.observe(&obs(215, &["Zoom.exe"])),
            Decision::Start {
                app: "Zoom.exe".into()
            }
        );
        let restored = Detector::default().with_preferences(["Zoom.exe".to_string()], []);
        assert_eq!(restored.always().collect::<Vec<_>>(), ["zoom"]);
    }

    #[test]
    fn nothing_is_proposed_while_recording_or_when_disabled() {
        let mut d = Detector::default();
        assert_eq!(d.observe(&rec(0, &["Zoom.exe"], None)), Decision::Nothing);
        assert_eq!(d.observe(&rec(30, &["Zoom.exe"], None)), Decision::Nothing);
        // Recording ends, the call goes on: still not proposed (seen).
        assert_eq!(d.observe(&obs(40, &["Zoom.exe"])), Decision::Nothing);
        assert_eq!(d.observe(&obs(60, &["Zoom.exe"])), Decision::Nothing);

        let mut off = Detector::new(Config {
            enabled: false,
            ..Config::mac()
        });
        assert_eq!(off.observe(&obs(0, &["Zoom.exe"])), Decision::Nothing);
    }

    #[test]
    fn end_of_the_call_suggests_stop_then_stops() {
        let mut d = Detector::default();
        let app = Some("Zoom.exe");
        assert_eq!(
            d.observe(&rec(0, &["Zoom.exe", "chrome.exe"], app)),
            Decision::Nothing
        );
        // Zoom lets go, a browser still holds the microphone: the call is over.
        assert_eq!(
            d.observe(&rec(5, &["chrome.exe"], app)),
            Decision::SuggestStop {
                app: "Zoom.exe".into(),
                deadline_ms: 65_000
            }
        );
        // Said once only.
        assert_eq!(d.observe(&rec(10, &[], app)), Decision::Nothing);
        assert_eq!(d.observe(&rec(64, &[], app)), Decision::Nothing);
        assert_eq!(
            d.observe(&rec(65, &[], app)),
            Decision::Stop {
                app: "Zoom.exe".into()
            }
        );
        assert_eq!(d.observe(&rec(70, &[], app)), Decision::Nothing);
    }

    #[test]
    fn stop_is_withdrawn_by_sound_by_return_or_by_the_user() {
        let app = Some("Zoom.exe");
        let suggest = |d: &mut Detector| {
            d.observe(&rec(0, &["Zoom.exe"], app));
            d.observe(&rec(5, &[], app))
        };
        let mut d = Detector::default();
        suggest(&mut d);
        let heard = Observation {
            other_sound: true,
            ..rec(20, &[], app)
        };
        assert_eq!(d.observe(&heard), Decision::KeepRecording);
        assert_eq!(
            d.observe(&rec(30, &[], app)),
            Decision::Nothing,
            "nothing held, nothing to end"
        );

        let mut d = Detector::default();
        suggest(&mut d);
        assert_eq!(
            d.observe(&rec(20, &["Zoom.exe"], app)),
            Decision::KeepRecording
        );
        // Held again: the end can be suggested again afterwards.
        assert!(matches!(
            d.observe(&rec(25, &[], app)),
            Decision::SuggestStop { .. }
        ));

        let mut d = Detector::default();
        suggest(&mut d);
        d.keep_recording();
        assert_eq!(d.observe(&rec(100, &[], app)), Decision::Nothing);
    }

    #[test]
    fn app_never_seen_at_the_microphone_does_not_end() {
        let mut d = Detector::default();
        assert_eq!(d.observe(&rec(0, &[], Some("Zoom.exe"))), Decision::Nothing);
        assert_eq!(d.observe(&rec(5, &[], Some("Zoom.exe"))), Decision::Nothing);
    }

    #[test]
    fn all_system_sound_follows_any_video_app() {
        let mut d = Decision::Nothing;
        let mut det = Detector::default();
        assert_eq!(det.observe(&rec(0, &["chrome.exe"], None)), d);
        assert_eq!(
            det.observe(&rec(5, &["spotify.exe"], None)),
            Decision::SuggestStop {
                app: "chrome.exe".into(),
                deadline_ms: 65_000
            }
        );
        d = det.observe(&rec(10, &[], None));
        assert_eq!(d, Decision::Nothing);
    }

    #[test]
    fn observation_and_decision_json() {
        let o: Observation =
            serde_json::from_str(r#"{"now_ms":5,"mic_users":["Zoom.exe"],"recording":false}"#)
                .unwrap();
        assert_eq!(o.recorded_app, None);
        assert_eq!(
            serde_json::to_string(&Decision::Propose {
                app: "Zoom.exe".into()
            })
            .unwrap(),
            r#"{"type":"propose","app":"Zoom.exe"}"#
        );
        assert_eq!(
            serde_json::to_string(&Decision::Nothing).unwrap(),
            r#"{"type":"nothing"}"#
        );
    }
}
