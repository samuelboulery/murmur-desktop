//! The server's state machine with fake processes, a fake clock and a fake
//! `llama-server` HTTP endpoint.

use super::*;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

/// What a fake process does once started.
#[derive(Clone, Copy)]
enum Plan {
    Runs,
    ExitsAtOnce(i32),
}

#[derive(Default)]
struct World {
    spawned: Vec<(PathBuf, Vec<String>)>,
    plans: VecDeque<Plan>,
    /// Exit state of each spawned process, settable by the test.
    exits: Vec<Arc<Mutex<Exited>>>,
    stops: usize,
    executables: HashMap<u32, String>,
    terminated: Vec<u32>,
}

#[derive(Clone)]
struct FakeHost {
    world: Arc<Mutex<World>>,
    clock: Arc<Mutex<Instant>>,
}

struct FakeProcess {
    id: u32,
    exit: Arc<Mutex<Exited>>,
    world: Arc<Mutex<World>>,
}

impl ServerProcess for FakeProcess {
    fn id(&self) -> u32 {
        self.id
    }
    fn exited(&mut self) -> Exited {
        *self.exit.lock().unwrap()
    }
    fn stop(&mut self) {
        let mut exit = self.exit.lock().unwrap();
        if exit.is_none() {
            *exit = Some(None);
            self.world.lock().unwrap().stops += 1;
        }
    }
}

impl Host for FakeHost {
    fn spawn(
        &self,
        exe: &Path,
        args: &[String],
        _log: &Path,
    ) -> io::Result<Box<dyn ServerProcess>> {
        let mut world = self.world.lock().unwrap();
        world.spawned.push((exe.to_path_buf(), args.to_vec()));
        let exit = match world.plans.pop_front().unwrap_or(Plan::Runs) {
            Plan::Runs => None,
            Plan::ExitsAtOnce(code) => Some(Some(code)),
        };
        let exit = Arc::new(Mutex::new(exit));
        world.exits.push(exit.clone());
        Ok(Box::new(FakeProcess {
            id: 5000 + world.spawned.len() as u32,
            exit,
            world: self.world.clone(),
        }))
    }
    fn executable(&self, pid: u32) -> Option<String> {
        self.world.lock().unwrap().executables.get(&pid).cloned()
    }
    fn terminate(&self, pid: u32) {
        self.world.lock().unwrap().terminated.push(pid);
    }
    fn now(&self) -> Instant {
        *self.clock.lock().unwrap()
    }
}

/// A fake `llama-server`: `/health` answers 503 `loading` times then 200,
/// `/v1/chat/completions` answers `reply`.
fn fake_endpoint(loading: usize, reply: &'static str) -> (u16, Arc<AtomicUsize>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let health_calls = Arc::new(AtomicUsize::new(0));
    let calls = health_calls.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap_or(0);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            let mut body = vec![0; length];
            let _ = std::io::Read::read_exact(&mut reader, &mut body);
            let (code, text) = if first.contains("/health") {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                if n < loading {
                    (
                        "503 Service Unavailable",
                        r#"{"status":"loading model"}"#.to_string(),
                    )
                } else {
                    ("200 OK", r#"{"status":"ok"}"#.to_string())
                }
            } else {
                let answer = serde_json::json!({
                    "choices": [{"message": {"role": "assistant", "content": reply,
                                             "reasoning_content": "thinking out loud"}}]
                });
                ("200 OK", answer.to_string())
            };
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (port, health_calls)
}

struct Bench {
    host: FakeHost,
    supervisor: Supervisor<FakeHost>,
    layout: Layout,
    model: PathBuf,
    states: Arc<Mutex<Vec<TextServerState>>>,
    _dir: tempfile::TempDir,
}

const ARM_FIRST: &[&str] = &["win-arm64", "win-x64"];

fn bench(variants: &'static [&'static str], installed: &[&str], port: u16) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        engines: dir.path().join("llama"),
        data: dir.path().join("data"),
    };
    for variant in installed {
        let exe = layout.executable(variant);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"").unwrap();
    }
    let model = dir.path().join("tiny.gguf");
    fs::write(&model, b"GGUF").unwrap();
    let host = FakeHost {
        world: Arc::default(),
        clock: Arc::new(Mutex::new(Instant::now())),
    };
    let states = Arc::new(Mutex::new(Vec::new()));
    let sink = states.clone();
    let supervisor = Supervisor::new(
        host.clone(),
        port,
        variants,
        Box::new(move |state| sink.lock().unwrap().push(state.clone())),
    );
    Bench {
        host,
        supervisor,
        layout,
        model,
        states,
        _dir: dir,
    }
}

impl Bench {
    fn advance(&self, secs: u64) {
        *self.host.clock.lock().unwrap() += Duration::from_secs(secs);
    }
    fn spawned(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.host.world.lock().unwrap().spawned.clone()
    }
}

#[test]
fn the_server_starts_with_the_macs_arguments_and_waits_for_health() {
    let (port, health) = fake_endpoint(2, "Hello.");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    b.supervisor.ensure(&b.layout, &b.model).unwrap();

    assert_eq!(health.load(Ordering::SeqCst), 3, "503, 503, then 200");
    let spawned = b.spawned();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].0, b.layout.executable("macos-arm64"));
    let mut expected: Vec<String> = ["--host", "127.0.0.1", "--port"].map(String::from).to_vec();
    expected.push(port.to_string());
    expected.push("-m".into());
    expected.push(b.model.to_string_lossy().into_owned());
    expected.extend(
        [
            "-c",
            "8192",
            "-ngl",
            "99",
            "--no-webui",
            "--jinja",
            "-np",
            "1",
        ]
        .map(String::from),
    );
    assert_eq!(spawned[0].1, expected);
    assert_eq!(fs::read_to_string(b.layout.pid_file()).unwrap(), "5001");
    assert_eq!(
        b.supervisor.state(),
        TextServerState::Running {
            model: "tiny.gguf".into()
        }
    );
    assert!(matches!(
        b.states.lock().unwrap()[0],
        TextServerState::Starting { .. }
    ));

    // Same model: the running server is kept.
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    assert_eq!(b.spawned().len(), 1);
}

#[test]
fn a_request_gets_the_content_and_never_the_reasoning() {
    let (port, _) = fake_endpoint(0, "<think>hm</think> A short answer. ");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    let answer = b
        .supervisor
        .with(&b.layout, &b.model, &|base| {
            client::local_chat(base, "Sum up.", "Hello.")
        })
        .unwrap();
    assert_eq!(answer, "A short answer.");
}

#[test]
fn an_idle_server_stops_after_five_minutes() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    b.supervisor.with(&b.layout, &b.model, &|_| Ok(())).unwrap();
    b.advance(IDLE_STOP_SECS - 1);
    assert!(!b.supervisor.stop_if_idle());
    b.advance(1);
    assert!(b.supervisor.stop_if_idle());
    assert_eq!(b.supervisor.state(), TextServerState::Stopped);
    assert_eq!(b.host.world.lock().unwrap().stops, 1);
    assert!(!b.layout.pid_file().exists(), "the pid note goes with it");
    assert!(!b.supervisor.stop_if_idle(), "nothing left to stop");
}

#[test]
fn a_request_under_way_keeps_the_server() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    let stopped = b
        .supervisor
        .with(&b.layout, &b.model, &|_| {
            b.advance(IDLE_STOP_SECS * 2);
            Ok(b.supervisor.stop_if_idle())
        })
        .unwrap();
    assert!(!stopped);
    // The idle time counts from the end of the request.
    assert!(!b.supervisor.stop_if_idle());
}

#[test]
fn closing_does_not_wait_for_the_request_under_way() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    b.supervisor
        .with(&b.layout, &b.model, &|_| {
            // `stop` would wait here for ever: the request holds the turn.
            b.supervisor.close();
            assert_eq!(b.host.world.lock().unwrap().stops, 1);
            Ok(())
        })
        .unwrap();
    // Nothing starts once klythi is closing.
    let error = b
        .supervisor
        .with(&b.layout, &b.model, &|_| Ok(()))
        .unwrap_err();
    assert_eq!(error.code, ApiErrorCode::Cancelled);
    assert_eq!(b.spawned().len(), 1);
}

#[test]
fn another_model_stops_the_server_and_starts_it_again() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    let other = b.model.with_file_name("other.gguf");
    fs::write(&other, b"GGUF").unwrap();
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    b.supervisor.ensure(&b.layout, &other).unwrap();
    assert_eq!(b.spawned().len(), 2);
    assert_eq!(b.host.world.lock().unwrap().stops, 1);
    assert!(b.supervisor.serves(&other));
    assert!(!b.supervisor.serves(&b.model));
}

#[test]
fn a_server_that_died_is_started_again() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    *b.host.world.lock().unwrap().exits[0].lock().unwrap() = Some(Some(1));
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    assert_eq!(b.spawned().len(), 2);
}

#[test]
fn an_orphan_llama_server_is_stopped_before_the_start() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(&["macos-arm64"], &["macos-arm64"], port);
    fs::create_dir_all(&b.layout.data).unwrap();
    fs::write(b.layout.pid_file(), "4242\n").unwrap();
    b.host.world.lock().unwrap().executables.insert(
        4242,
        r"C:\Program Files\klythi\resources\llama\win-x64\llama-server.exe".into(),
    );
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    assert_eq!(b.host.world.lock().unwrap().terminated, vec![4242]);
    assert_eq!(fs::read_to_string(b.layout.pid_file()).unwrap(), "5001");
}

#[test]
fn only_a_live_llama_server_is_taken_for_an_orphan() {
    let dir = tempfile::tempdir().unwrap();
    let note = dir.path().join(PID_FILE);
    let host = FakeHost {
        world: Arc::default(),
        clock: Arc::new(Mutex::new(Instant::now())),
    };
    host.world.lock().unwrap().executables.extend([
        (4242, "/Applications/klythi.app/llama-server".to_string()),
        (77, "/usr/bin/vim".into()),
    ]);
    let orphan = |text: Option<&str>| {
        if let Some(text) = text {
            fs::write(&note, text).unwrap();
        }
        let stopped = stop_orphan(&host, &note);
        assert!(!note.exists(), "the note is always removed");
        stopped
    };
    assert_eq!(orphan(Some("4242\n")), Some(4242));
    assert_eq!(orphan(Some("77")), None, "a pid given to another program");
    assert_eq!(orphan(Some("31337")), None, "a pid that is gone");
    assert_eq!(orphan(Some("not a pid")), None);
    assert_eq!(orphan(Some("1")), None);
    assert_eq!(orphan(None), None, "no note");
    assert_eq!(host.world.lock().unwrap().terminated, vec![4242]);
}

#[test]
fn an_illegal_instruction_at_start_moves_to_the_x64_build_for_good() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(ARM_FIRST, &["win-arm64", "win-x64"], port);
    b.host
        .world
        .lock()
        .unwrap()
        .plans
        .push_back(Plan::ExitsAtOnce(ILLEGAL_INSTRUCTION));
    b.supervisor.ensure(&b.layout, &b.model).unwrap();
    let spawned = b.spawned();
    assert_eq!(spawned.len(), 2);
    assert_eq!(spawned[0].0, b.layout.executable("win-arm64"));
    assert_eq!(spawned[1].0, b.layout.executable("win-x64"));
    assert_eq!(b.supervisor.variant(), Some("win-x64"));
    assert_eq!(
        fs::read_to_string(b.layout.data.join(VARIANT_FILE)).unwrap(),
        "win-x64"
    );
    // The next launches go straight to it.
    assert_eq!(b.layout.pick(ARM_FIRST).unwrap().0, "win-x64");
}

#[test]
fn an_illegal_instruction_at_the_first_request_is_retried_on_x64() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(ARM_FIRST, &["win-arm64", "win-x64"], port);
    let calls = AtomicUsize::new(0);
    let answer = b
        .supervisor
        .with(&b.layout, &b.model, &|_| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                *b.host.world.lock().unwrap().exits[0].lock().unwrap() =
                    Some(Some(ILLEGAL_INSTRUCTION));
                return Err(ApiError::new(ApiErrorCode::Network, "connection reset"));
            }
            Ok("answer")
        })
        .unwrap();
    assert_eq!(answer, "answer");
    assert_eq!(b.supervisor.variant(), Some("win-x64"));
    assert_eq!(b.spawned().len(), 2);
}

#[test]
fn another_crash_is_an_error_with_the_end_of_the_log() {
    let (port, _) = fake_endpoint(0, "ok");
    let b = bench(ARM_FIRST, &["win-arm64", "win-x64"], port);
    fs::create_dir_all(&b.layout.data).unwrap();
    b.host
        .world
        .lock()
        .unwrap()
        .plans
        .push_back(Plan::ExitsAtOnce(1));
    let error = b.supervisor.ensure(&b.layout, &b.model).unwrap_err();
    assert_eq!(error.code, ApiErrorCode::Internal);
    assert!(
        error.message.contains("exit code Some(1)"),
        "{}",
        error.message
    );
    assert_eq!(b.spawned().len(), 1, "no fallback for an ordinary crash");
    assert!(matches!(
        b.supervisor.state(),
        TextServerState::Failed { .. }
    ));
    assert!(!b.layout.data.join(VARIANT_FILE).exists());
}

#[test]
fn a_missing_engine_or_model_is_said_before_anything_starts() {
    let b = bench(ARM_FIRST, &[], 1);
    let error = b.supervisor.ensure(&b.layout, &b.model).unwrap_err();
    assert_eq!(error.code, ApiErrorCode::MissingTool);
    assert!(
        error.message.contains("text engine not installed"),
        "{}",
        error.message
    );

    let b = bench(ARM_FIRST, &["win-x64"], 1);
    assert_eq!(
        b.layout.pick(ARM_FIRST).unwrap().0,
        "win-x64",
        "x64 alone is enough"
    );
    let error = b
        .supervisor
        .ensure(&b.layout, &b.layout.data.join("missing.gguf"))
        .unwrap_err();
    assert_eq!(error.code, ApiErrorCode::NoTextModel);
    assert!(b.spawned().is_empty());
}

#[test]
fn each_machine_gets_its_builds() {
    assert_eq!(variants_for("windows", "aarch64"), ["win-arm64", "win-x64"]);
    assert_eq!(variants_for("windows", "x86_64"), ["win-x64"]);
    assert_eq!(variants_for("macos", "aarch64"), ["macos-arm64"]);
    assert!(variants_for("linux", "x86_64").is_empty());
    assert_eq!(executable_name("win-x64"), "llama-server.exe");
    assert_eq!(executable_name("macos-arm64"), "llama-server");
    assert_eq!(ILLEGAL_INSTRUCTION as u32, 0xC000_001D);
}

#[test]
fn the_log_tail_quotes_the_last_three_lines() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join(LOG_FILE);
    assert!(log_tail(&log).contains(LOG_FILE));
    fs::write(&log, "one\ntwo\n\nthree\nbind: address already in use\n").unwrap();
    assert_eq!(
        log_tail(&log),
        "Log: two / three / bind: address already in use"
    );
}
