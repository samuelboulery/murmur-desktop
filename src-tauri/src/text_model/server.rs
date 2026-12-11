//! The bundled `llama-server`: one at a time, started at the first request,
//! stopped after `IDLE_STOP_SECS` without one and when the app closes. Port
//! of `MoteurLocal.Serveur` (MoteurLocal.swift).
//!
//! The process, the clock and the orphan lookup go through [`Host`], so the
//! state machine is tested with fake processes and a fake clock.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use log::{info, warn};

use super::client;
use crate::api::text_model::{
    TextServerState, IDLE_STOP_SECS, LLAMA_SERVER, SERVER_START_TIMEOUT_SECS,
};
use crate::api::{ApiError, ApiErrorCode, ApiResult};

/// Exit code of a Windows process that ran an instruction the processor
/// does not have (`STATUS_ILLEGAL_INSTRUCTION`): what the official
/// `win-arm64` build does on some ARM machines at its first inference.
pub const ILLEGAL_INSTRUCTION: i32 = 0xC000_001D_u32 as i32;
/// File of the data folder that remembers the variant to use, once the
/// first one crashed. Not a setting: the user has nothing to choose.
pub const VARIANT_FILE: &str = "llama-variant";
/// Next to the data folder's other files, as on the Mac
/// (`MoteurLocal.fichierPid`, `Serveur.journalServeur`).
pub const PID_FILE: &str = "llama-server.pid";
pub const LOG_FILE: &str = "llama-server.log";
/// `/health` answers 503 while the model loads (MoteurLocal.swift, `attendre`).
const HEALTH_POLL: Duration = Duration::from_millis(300);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an orphan may take to go (MoteurLocal.swift: 30 x 100 ms).
const ORPHAN_WAIT: Duration = Duration::from_secs(3);
/// How long our own server may take to stop on SIGTERM before it is killed.
#[cfg(unix)]
const STOP_WAIT: Duration = Duration::from_secs(5);
/// How often the idle watcher looks at the clock.
const WATCH_EVERY: Duration = Duration::from_secs(10);

/// The engine builds murmur may ship, in the order they are tried.
pub fn variants_for(os: &str, arch: &str) -> &'static [&'static str] {
    match (os, arch) {
        // The arm64 build first; the x64 one runs under emulation when the
        // arm64 one hits an instruction the processor lacks.
        ("windows", "aarch64") => &["win-arm64", "win-x64"],
        ("windows", "x86_64") => &["win-x64"],
        ("macos", "aarch64") => &["macos-arm64"],
        _ => &[],
    }
}

/// The variants of the machine this runs on.
pub fn variants() -> &'static [&'static str] {
    variants_for(std::env::consts::OS, std::env::consts::ARCH)
}

fn executable_name(variant: &str) -> String {
    if variant.starts_with("win-") {
        format!("{LLAMA_SERVER}.exe")
    } else {
        LLAMA_SERVER.to_string()
    }
}

/// The server's arguments (MoteurLocal.swift, `assurer`).
pub fn server_args(port: u16, model: &Path) -> Vec<String> {
    [
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "-m",
        &model.to_string_lossy(),
        "-c",
        &murmur_core::text_models::CONTEXT_TOKENS.to_string(),
        "-ngl",
        "99",
        "--no-webui",
        "--jinja",
        "-np",
        "1",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect()
}

/// Where the engines are and where the server keeps its files.
#[derive(Clone, Debug)]
pub struct Layout {
    /// `resources/llama`, one folder per variant.
    pub engines: PathBuf,
    /// The app's data folder.
    pub data: PathBuf,
}

impl Layout {
    pub fn executable(&self, variant: &str) -> PathBuf {
        self.engines.join(variant).join(executable_name(variant))
    }

    pub fn pid_file(&self) -> PathBuf {
        self.data.join(PID_FILE)
    }

    pub fn log_file(&self) -> PathBuf {
        self.data.join(LOG_FILE)
    }

    fn remembered(&self) -> Option<String> {
        let text = fs::read_to_string(self.data.join(VARIANT_FILE)).ok()?;
        Some(text.trim().to_string())
    }

    /// The variant to start: the remembered one, or the first of the list,
    /// then the next ones whose executable is there.
    pub fn pick(&self, variants: &'static [&'static str]) -> ApiResult<(&'static str, PathBuf)> {
        let start = self
            .remembered()
            .and_then(|kept| variants.iter().position(|v| *v == kept))
            .unwrap_or(0);
        variants[start..]
            .iter()
            .map(|v| (*v, self.executable(v)))
            .find(|(_, exe)| exe.is_file())
            .ok_or_else(|| {
                let wanted = variants.first().copied().unwrap_or("this platform");
                ApiError::new(
                    ApiErrorCode::MissingTool,
                    format!(
                        "text engine not installed: no {} under {}",
                        executable_name(wanted),
                        self.engines.join(wanted).display()
                    ),
                )
            })
    }

    /// After `from` crashed: the next variant that is there, remembered for
    /// the next launches. `None` when there is none.
    pub fn fall_back(&self, variants: &'static [&'static str], from: &str) -> Option<&'static str> {
        let at = variants.iter().position(|v| *v == from)?;
        let next = variants[at + 1..]
            .iter()
            .copied()
            .find(|v| self.executable(v).is_file())?;
        if let Err(e) = fs::create_dir_all(&self.data)
            .and_then(|()| fs::write(self.data.join(VARIANT_FILE), next))
        {
            warn!("The text engine variant {next} could not be remembered: {e}");
        }
        warn!("The {from} text engine crashed on an illegal instruction; using {next}");
        Some(next)
    }
}

/// `None` while it runs; its exit code once it has ended (`None` inside when
/// a signal ended it).
pub type Exited = Option<Option<i32>>;

/// A started server.
pub trait ServerProcess: Send {
    fn id(&self) -> u32;
    fn exited(&mut self) -> Exited;
    /// Stops it and waits for it to be gone.
    fn stop(&mut self);
}

/// What the supervisor needs from the system.
pub trait Host: Send + Sync {
    fn spawn(&self, exe: &Path, args: &[String], log: &Path) -> io::Result<Box<dyn ServerProcess>>;
    /// Full path of the executable of `pid`, `None` when there is no such process.
    fn executable(&self, pid: u32) -> Option<String>;
    /// Stops `pid` and waits a little for it to be gone.
    fn terminate(&self, pid: u32);
    fn now(&self) -> Instant;
}

fn is_server_executable(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = name.to_ascii_lowercase();
    name == LLAMA_SERVER || name == format!("{LLAMA_SERVER}.exe")
}

/// Stops the server a previous run left behind, and only it: the noted pid
/// must still be a `llama-server` (a pid given to another program is left
/// alone). The note is removed in every case. Returns the pid stopped.
/// (MoteurLocal.swift, `arreterOrphelin`.)
pub fn stop_orphan(host: &dyn Host, pid_file: &Path) -> Option<u32> {
    let text = fs::read_to_string(pid_file).ok()?;
    if let Err(e) = fs::remove_file(pid_file) {
        warn!("The server's pid note could not be removed: {e}");
    }
    let pid: u32 = text.trim().parse().ok()?;
    if pid <= 1 || pid == std::process::id() {
        return None;
    }
    if !is_server_executable(&host.executable(pid)?) {
        return None;
    }
    host.terminate(pid);
    info!("A llama-server left by a previous run was stopped");
    Some(pid)
}

/// The last three lines of the server's log, for a failure to say its cause
/// (port taken, unreadable model). MoteurLocal.swift, `finJournal`.
pub fn log_tail(log: &Path) -> String {
    let Ok(bytes) = fs::read(log) else {
        return format!("Log: {}", log.display());
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return format!("Log: {}", log.display());
    }
    format!(
        "Log: {}",
        lines[lines.len().saturating_sub(3)..].join(" / ")
    )
}

enum NotReady {
    Exited(Option<i32>),
    TimedOut,
    Closing,
}

struct Inner {
    child: Option<Box<dyn ServerProcess>>,
    model: Option<PathBuf>,
    variant: Option<&'static str>,
    pid_file: Option<PathBuf>,
    last_used: Instant,
}

/// The key the bundled server asks of every request, drawn once per run of
/// murmur and handed to the server in its environment (`LLAMA_API_KEY`).
/// The port is fixed and local: without the key, any other program of the
/// machine could have the model read what it likes while it runs.
pub fn api_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| uuid::Uuid::new_v4().simple().to_string())
}

/// The one server of the app.
pub struct Supervisor<H: Host> {
    host: H,
    port: u16,
    variants: &'static [&'static str],
    on_change: Box<dyn Fn(&TextServerState) + Send + Sync>,
    inner: Mutex<Inner>,
    /// Held for a whole request: one at a time, as the server (`-np 1`).
    /// ponytail: requests queue here; a real queue if two models ever serve
    /// side by side.
    turn: Mutex<()>,
    state: Mutex<TextServerState>,
    watching: AtomicBool,
    /// Set by `close`: murmur is quitting, nothing starts any more.
    closing: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl<H: Host> Supervisor<H> {
    pub fn new(
        host: H,
        port: u16,
        variants: &'static [&'static str],
        on_change: Box<dyn Fn(&TextServerState) + Send + Sync>,
    ) -> Self {
        let now = host.now();
        Self {
            host,
            port,
            variants,
            on_change,
            inner: Mutex::new(Inner {
                child: None,
                model: None,
                variant: None,
                pid_file: None,
                last_used: now,
            }),
            turn: Mutex::new(()),
            state: Mutex::new(TextServerState::Stopped),
            watching: AtomicBool::new(false),
            closing: AtomicBool::new(false),
        }
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn state(&self) -> TextServerState {
        lock(&self.state).clone()
    }

    /// The variant of the running server.
    pub fn variant(&self) -> Option<&'static str> {
        lock(&self.inner).variant
    }

    /// True when the server runs or starts with `model`.
    pub fn serves(&self, model: &Path) -> bool {
        lock(&self.inner).model.as_deref() == Some(model)
    }

    fn publish(&self, state: TextServerState) {
        *lock(&self.state) = state.clone();
        (self.on_change)(&state);
    }

    /// Runs `work` with the server ready on `model`; waits for the requests
    /// before it. The idle time counts from the end of the last one.
    pub fn with<T>(
        &self,
        layout: &Layout,
        model: &Path,
        work: &dyn Fn(&str) -> ApiResult<T>,
    ) -> ApiResult<T> {
        let _turn = lock(&self.turn);
        self.run(layout, model, work)
    }

    /// `with`, but `Busy` when a request already holds the server.
    pub fn try_with<T>(
        &self,
        layout: &Layout,
        model: &Path,
        work: &dyn Fn(&str) -> ApiResult<T>,
    ) -> ApiResult<T> {
        let _turn = self.turn.try_lock().map_err(|_| {
            ApiError::new(
                ApiErrorCode::Busy,
                "the text model is answering another request",
            )
        })?;
        self.run(layout, model, work)
    }

    fn run<T>(
        &self,
        layout: &Layout,
        model: &Path,
        work: &dyn Fn(&str) -> ApiResult<T>,
    ) -> ApiResult<T> {
        self.ensure(layout, model)?;
        let base = self.base_url();
        let mut answer = work(&base);
        // The arm64 build may die at its first inference rather than at start.
        if answer.is_err() && self.fell_back_after_crash(layout) {
            self.ensure(layout, model)?;
            answer = work(&base);
        }
        lock(&self.inner).last_used = self.host.now();
        answer
    }

    /// True when the server died of an illegal instruction and another
    /// variant is there to take over.
    fn fell_back_after_crash(&self, layout: &Layout) -> bool {
        let mut inner = lock(&self.inner);
        // The request fails as the process dies: give its exit a moment.
        let mut exited = None;
        for _ in 0..10 {
            exited = inner.child.as_mut().and_then(|c| c.exited());
            if exited.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let Some(code) = exited else { return false };
        let variant = inner.variant;
        self.stop_locked(&mut inner);
        warn!("llama-server ended during a request (exit code {code:?})");
        code == Some(ILLEGAL_INSTRUCTION)
            && variant.is_some_and(|v| layout.fall_back(self.variants, v).is_some())
    }

    /// The server ready on `model`, started when needed. Returns once
    /// `/health` answers 200.
    pub fn ensure(&self, layout: &Layout, model: &Path) -> ApiResult<()> {
        if !model.is_file() {
            return Err(ApiError::new(
                ApiErrorCode::NoTextModel,
                format!(
                    "local model missing: {}. Download it in Models.",
                    model.display()
                ),
            ));
        }
        let mut inner = lock(&self.inner);
        let alive = inner.child.as_mut().is_some_and(|c| c.exited().is_none());
        if alive && inner.model.as_deref() == Some(model) {
            inner.last_used = self.host.now();
            return Ok(());
        }
        let result = self.start_locked(&mut inner, layout, model);
        match &result {
            Ok(()) => self.publish(TextServerState::Running {
                model: file_name(model),
            }),
            Err(e) => {
                log::error!("The text engine did not start: {e}");
                self.publish(TextServerState::Failed {
                    message: e.message.clone(),
                });
            }
        }
        result
    }

    fn start_locked(&self, inner: &mut Inner, layout: &Layout, model: &Path) -> ApiResult<()> {
        // One attempt per variant at most: each crash moves to the next one.
        for _ in 0..self.variants.len().max(1) {
            self.stop_locked(inner);
            if self.closing.load(Ordering::SeqCst) {
                return Err(ApiError::new(
                    ApiErrorCode::Cancelled,
                    "murmur is closing: the text engine does not start",
                ));
            }
            let (variant, exe) = layout.pick(self.variants)?;
            // A server left by a murmur killed outright holds the port.
            stop_orphan(&self.host, &layout.pid_file());
            self.publish(TextServerState::Starting {
                model: file_name(model),
            });
            fs::create_dir_all(&layout.data).map_err(|e| {
                ApiError::new(ApiErrorCode::Io, format!("{}: {e}", layout.data.display()))
            })?;
            let child = self
                .host
                .spawn(&exe, &server_args(self.port, model), &layout.log_file())
                .map_err(|e| {
                    ApiError::new(
                        ApiErrorCode::Internal,
                        format!("the text engine could not start ({}): {e}", exe.display()),
                    )
                })?;
            if let Err(e) = fs::write(layout.pid_file(), child.id().to_string()) {
                warn!("The server's pid could not be noted: {e}");
            }
            info!(
                "llama-server ({variant}) started on port {}, model {}",
                self.port,
                file_name(model)
            );
            inner.child = Some(child);
            inner.model = Some(model.to_path_buf());
            inner.variant = Some(variant);
            inner.pid_file = Some(layout.pid_file());
            match self.wait_ready(inner) {
                Ok(()) => {
                    inner.last_used = self.host.now();
                    return Ok(());
                }
                Err(NotReady::Exited(code)) => {
                    self.stop_locked(inner);
                    if code == Some(ILLEGAL_INSTRUCTION)
                        && layout.fall_back(self.variants, variant).is_some()
                    {
                        continue;
                    }
                    return Err(ApiError::new(
                        ApiErrorCode::Internal,
                        format!(
                            "the text engine stopped while starting (exit code {code:?}). {}",
                            log_tail(&layout.log_file())
                        ),
                    ));
                }
                Err(NotReady::Closing) => {
                    self.stop_locked(inner);
                    return Err(ApiError::new(
                        ApiErrorCode::Cancelled,
                        "murmur is closing: the text engine does not start",
                    ));
                }
                Err(NotReady::TimedOut) => {
                    self.stop_locked(inner);
                    return Err(ApiError::new(
                        ApiErrorCode::Internal,
                        format!(
                            "the text engine did not answer within {SERVER_START_TIMEOUT_SECS} s. {}",
                            log_tail(&layout.log_file())
                        ),
                    ));
                }
            }
        }
        Err(ApiError::new(
            ApiErrorCode::Internal,
            "no text engine variant could start",
        ))
    }

    fn wait_ready(&self, inner: &mut Inner) -> Result<(), NotReady> {
        let health = format!("{}/health", self.base_url());
        let deadline = self.host.now() + Duration::from_secs(SERVER_START_TIMEOUT_SECS);
        while self.host.now() < deadline {
            if self.closing.load(Ordering::SeqCst) {
                return Err(NotReady::Closing);
            }
            if let Some(code) = inner.child.as_mut().and_then(|c| c.exited()) {
                return Err(NotReady::Exited(code));
            }
            if client::status(&health, HEALTH_TIMEOUT) == Some(200) {
                return Ok(());
            }
            std::thread::sleep(HEALTH_POLL);
        }
        Err(NotReady::TimedOut)
    }

    fn stop_locked(&self, inner: &mut Inner) {
        inner.model = None;
        inner.variant = None;
        if let Some(pid_file) = inner.pid_file.take() {
            let _ = fs::remove_file(pid_file);
        }
        if let Some(mut child) = inner.child.take() {
            child.stop();
            info!("llama-server stopped");
        }
    }

    /// Stops the server and frees its memory. Waits for a request under way.
    pub fn stop(&self) {
        let _turn = lock(&self.turn);
        let mut inner = lock(&self.inner);
        let running = inner.child.is_some();
        self.stop_locked(&mut inner);
        drop(inner);
        if running || self.state() != TextServerState::Stopped {
            self.publish(TextServerState::Stopped);
        }
    }

    /// Stops the server at once, for the app's exit. Unlike `stop`, it does
    /// not wait for the request under way, which may last minutes and would
    /// freeze the window that is closing: that request fails, and nothing
    /// starts afterwards. A start under way gives up at its next health poll.
    pub fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let mut inner = lock(&self.inner);
        self.stop_locked(&mut inner);
    }

    /// Stops the server when no request came for `IDLE_STOP_SECS`, or when
    /// it ended by itself. True when it stopped it.
    pub fn stop_if_idle(&self) -> bool {
        let Ok(_turn) = self.turn.try_lock() else {
            return false; // a request under way keeps the server
        };
        let mut inner = lock(&self.inner);
        let Some(child) = inner.child.as_mut() else {
            return false;
        };
        let ended = child.exited().is_some();
        let idle = self.host.now().saturating_duration_since(inner.last_used)
            >= Duration::from_secs(IDLE_STOP_SECS);
        if !ended && !idle {
            return false;
        }
        self.stop_locked(&mut inner);
        drop(inner);
        self.publish(TextServerState::Stopped);
        true
    }
}

impl<H: Host + 'static> Supervisor<H> {
    /// Starts, once, the thread that stops an idle server.
    pub fn watch(&'static self) {
        if self.watching.swap(true, Ordering::SeqCst) {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("text-engine-idle".into())
            .spawn(move || loop {
                std::thread::sleep(WATCH_EVERY);
                self.stop_if_idle();
            });
        if let Err(e) = spawned {
            self.watching.store(false, Ordering::SeqCst);
            warn!("The text engine's idle watcher did not start: {e}");
        }
    }
}

/// The real processes and clock.
pub struct SystemHost;

struct SystemProcess(std::process::Child);

impl ServerProcess for SystemProcess {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn exited(&mut self) -> Exited {
        match self.0.try_wait() {
            Ok(Some(status)) => Some(status.code()),
            Ok(None) => None,
            Err(e) => {
                warn!("llama-server's state could not be read: {e}");
                None
            }
        }
    }

    fn stop(&mut self) {
        if self.exited().is_some() {
            return;
        }
        // SIGTERM first: llama-server frees its memory and exits.
        #[cfg(unix)]
        if let Ok(pid) = libc::pid_t::try_from(self.0.id()) {
            // SAFETY: `kill` only sends a signal to our own child's pid,
            // which stays reserved until it is reaped below.
            unsafe { libc::kill(pid, libc::SIGTERM) };
            let until = Instant::now() + STOP_WAIT;
            while Instant::now() < until {
                if self.exited().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // On Windows `kill` is TerminateProcess: a server without a window
        // does not answer a polite `taskkill`.
        if let Err(e) = self.0.kill() {
            warn!("llama-server could not be stopped: {e}");
        }
        let _ = self.0.wait();
    }
}

impl Host for SystemHost {
    fn spawn(&self, exe: &Path, args: &[String], log: &Path) -> io::Result<Box<dyn ServerProcess>> {
        use std::process::{Command, Stdio};
        // The log stays on disk: without it a failed start says nothing.
        let out = fs::File::create(log)?;
        let err = out.try_clone()?;
        let mut command = Command::new(exe);
        command
            .args(args)
            // The server answers only who has the key of this run.
            .env("LLAMA_API_KEY", api_key())
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        if let Some(dir) = exe.parent() {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        Ok(Box::new(SystemProcess(command.spawn()?)))
    }

    fn executable(&self, pid: u32) -> Option<String> {
        executable_of(pid)
    }

    fn terminate(&self, pid: u32) {
        terminate_pid(pid);
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

#[cfg(target_os = "macos")]
fn executable_of(pid: u32) -> Option<String> {
    let pid = libc::c_int::try_from(pid).ok()?;
    let mut buffer = vec![0u8; 4096];
    // SAFETY: `buffer` is valid for writes of its whole length, which is
    // the size passed.
    let written =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let written = usize::try_from(written).ok().filter(|n| *n > 0)?;
    Some(String::from_utf8_lossy(&buffer[..written]).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn executable_of(pid: u32) -> Option<String> {
    fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(unix)]
fn terminate_pid(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    // SAFETY: plain signal calls; the pid was checked to be a llama-server.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let until = Instant::now() + ORPHAN_WAIT;
    // SAFETY: signal 0 only checks that the process exists.
    while Instant::now() < until && unsafe { libc::kill(pid, 0) } == 0 {
        std::thread::sleep(Duration::from_millis(100));
    }
}

// Not compiled on the Mac: written against the `windows` crate's sources.
#[cfg(windows)]
fn executable_of(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the handle comes from a successful `OpenProcess` and is closed
    // before returning; `buffer` outlives the call and `length` holds its
    // size in UTF-16 units, as the call expects.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let length = (length as usize).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

#[cfg(windows)]
fn terminate_pid(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    // SAFETY: the handle comes from a successful `OpenProcess` and is closed
    // before returning.
    unsafe {
        match OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
            Ok(process) => {
                if let Err(e) = TerminateProcess(process, 1) {
                    warn!("The orphan llama-server could not be stopped: {e}");
                }
                let _ = WaitForSingleObject(process, ORPHAN_WAIT.as_millis() as u32);
                let _ = CloseHandle(process);
            }
            Err(e) => warn!("The orphan llama-server could not be opened: {e}"),
        }
    }
}

#[cfg(test)]
mod tests;
