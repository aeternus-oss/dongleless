//! Keep Lovense Connect reachable over a local debugging port.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::cdp::{Debugger, DebuggerError};
use crate::win32::ProcessSystem;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Ready,
    Waiting,
    NotInstalled,
    Error,
}

/// Read-only: null in a window without `hy.toy`.
pub const READ_TOY_STATE: &str = concat!(
    r#"typeof hy==="object"&&hy&&hy.toy?"#,
    r#"[hy.toy.dongleConnect===true,hy.toy.connectToyType,!!hy.toy.donglelessSync]:null"#,
);
pub const DONGLE_IDENTITY: &str = "D:107:AABBCCDDEEFF;";
/// Lets Connect run without its USB adapter: marks the dongle as connected, gives it
/// an identity only when no real dongle reported one, and hides the update overlay.
/// Detects the features instead of comparing versions; false when they are missing.
pub const UNLOCK_DONGLE_UI: &str = r#"(function(){
if(typeof hy!=="object"||!hy||!hy.toy)return false;
var toy=hy.toy;
if(typeof toy.setConnectToyMethod!=="function"||!toy.serialPort)return false;
toy.dongleConnect=true;
var version=typeof toy.getDongleVersion==="function"?toy.getDongleVersion():toy.serialPort.version;
if(!version)toy.serialPort.version="D:107:AABBCCDDEEFF;";
Array.prototype.forEach.call(document.querySelectorAll(".dongleUpdate"),function(e){e.style.display="none"});
return true;
})()"#;
pub const SWITCH_TO_BLUETOOTH: &str =
    r#"hy.toy.connectToyType="bluetooth";hy.toy.setConnectToyMethod("bluetooth")"#;
/// Two gaps in Connect's Bluetooth mode, filled in memory:
/// - a toy card's switch asks the dongle to connect, even in Bluetooth mode, so it
///   is sent to the Bluetooth search Connect uses elsewhere;
/// - the cards were set up while Connect was still on the dongle and never hear
///   about Bluetooth toys, so each change of a toy's state is copied to them.
///
/// Returns false, changing nothing, until Connect's toy objects and interface exist; the
/// copying stops quietly while the toys are missing.
pub const REPAIR_BLUETOOTH: &str = r#"(function(){
if(typeof hy!=="object"||!hy||!hy.toy)return false;
var toys=hy.toy.toys;
if(typeof hy.toy.connectToy!=="function"||typeof hy.toy.searchToys!=="function"||!toys||typeof toys!=="object")return false;
var root=Array.from(document.querySelectorAll("*")).find(function(e){return e.__vue__&&e.__vue__.$store});
if(!root)return false;
var store=root.__vue__.$store;
if(!hy.toy.donglelessConnectToy){
var connectToy=hy.toy.connectToy;
hy.toy.donglelessConnectToy=connectToy;
hy.toy.connectToy=function(id){return hy.toy.connectToyType==="bluetooth"?hy.toy.searchToys(id):connectToy.apply(this,arguments)};
}
if(!hy.toy.donglelessSync){
var seen={};
hy.toy.donglelessSync=setInterval(function(){
var toys=typeof hy==="object"&&hy&&hy.toy&&hy.toy.toys,cards=store.state&&store.state.toys;
if(!toys||typeof toys!=="object"||!cards)return;
Object.keys(toys).forEach(function(id){
var toy=toys[id];
if(!toy)return;
var now=[toy.status,toy.select,toy.battery].join("|");
if(seen[id]===now||!cards[id])return;
seen[id]=now;
var change={};
change[id]={status:toy.status,select:toy.select,battery:toy.battery};
store.dispatch("editOneToy",change);
});
},500);
}
return true;
})()"#;

/// How long a running Connect may stay unreachable before it counts as an error.
pub const STARTUP_WINDOW: Duration = Duration::from_secs(60);
/// How long Connect must stay closed for its next appearance to count as a new launch.
/// A shorter gap is Connect restarting itself.
pub const CLOSED_WINDOW: Duration = Duration::from_secs(5);

pub const CONNECT_IMAGE_NAME: &str = "Lovense_Connect.exe";
pub const PORT_ARGUMENT: &str = "--remote-debugging-port=";
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long Connect may take to close by itself once asked through its debugging port.
pub const GRACEFUL_CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectProcess {
    pub pid: u32,
    pub debugging_port: Option<u16>,
}

pub trait ConnectProcesses {
    fn is_installed(&mut self) -> bool;
    fn running(&mut self) -> io::Result<Vec<ConnectProcess>>;
    fn close(&mut self) -> io::Result<()>;
    fn start(&mut self, debugging_port: u16) -> io::Result<()>;
    /// A held watch on the exit of `pid`, or `None` when none can be held, in which case
    /// Connect is listed again on every tick.
    fn watch(&mut self, _pid: u32) -> Option<Box<dyn ExitWatch>> {
        None
    }
}

/// The exit of one process, awaited without listing every process.
pub trait ExitWatch {
    /// Waits up to `timeout` and tells whether the process has exited; a zero timeout
    /// only polls.
    fn has_exited(&self, timeout: Duration) -> bool;
}

#[cfg(windows)]
impl ExitWatch for crate::win32::ProcessWatch {
    fn has_exited(&self, timeout: Duration) -> bool {
        self.wait(timeout)
    }
}

pub fn free_local_port() -> io::Result<u16> {
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(probe.local_addr()?.port())
}

pub type Launcher = Box<dyn FnMut(&Path, &[String], &Path) -> io::Result<()>>;
/// Asks the Connect behind a debugging port to close itself.
pub type BrowserCloser = Box<dyn FnMut(u16) -> Result<(), DebuggerError>>;
/// Holds a watch on a process's exit, or `None` when it cannot.
pub type WatchOpener = Box<dyn FnMut(u32) -> Option<Box<dyn ExitWatch>>>;

/// A held handle on the process on Windows; nothing elsewhere, where Connect never runs.
pub fn system_exit_watch(pid: u32) -> Option<Box<dyn ExitWatch>> {
    #[cfg(windows)]
    {
        crate::win32::ProcessWatch::open(pid)
            .ok()
            .map(|watch| Box::new(watch) as Box<dyn ExitWatch>)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// The per-user install of Connect and its processes. Never writes to its folder.
pub struct WindowsConnectProcesses<S: ProcessSystem> {
    exe: Option<PathBuf>,
    system: S,
    launch: Launcher,
    close_browser: BrowserCloser,
    open_watch: WatchOpener,
}

impl<S: ProcessSystem> WindowsConnectProcesses<S> {
    pub fn new(local_app_data: Option<&Path>, system: S) -> Self {
        Self::with_launcher(
            local_app_data,
            system,
            Box::new(crate::win32::launch_detached),
        )
    }

    pub fn with_launcher(local_app_data: Option<&Path>, system: S, launch: Launcher) -> Self {
        let exe = local_app_data
            .filter(|root| !root.as_os_str().is_empty())
            .map(|root| {
                root.join("Lovense")
                    .join("Connect")
                    .join(CONNECT_IMAGE_NAME)
            });
        Self {
            exe,
            system,
            launch,
            close_browser: Box::new(crate::cdp::close_browser),
            open_watch: Box::new(system_exit_watch),
        }
    }

    pub fn with_browser_closer(mut self, close_browser: BrowserCloser) -> Self {
        self.close_browser = close_browser;
        self
    }

    pub fn with_exit_watch(mut self, open_watch: WatchOpener) -> Self {
        self.open_watch = open_watch;
        self
    }

    /// Connect under `%LOCALAPPDATA%`.
    pub fn from_environment(system: S) -> Self {
        let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        Self::new(root.as_deref(), system)
    }

    /// The pid of every process running from this user's install, helpers included.
    fn own_processes(&mut self) -> io::Result<Vec<u32>> {
        let Some(exe) = &self.exe else {
            return Ok(Vec::new());
        };
        let expected = comparable_path(exe);
        let wanted_name = CONNECT_IMAGE_NAME.to_lowercase();
        let mut own = Vec::new();
        for process in self.system.list_processes()? {
            if process.name.to_lowercase() != wanted_name {
                continue;
            }
            let path = self.system.image_path(process.pid);
            if path.is_some_and(|path| comparable_path(Path::new(&path)) == expected) {
                own.push(process.pid);
            }
        }
        Ok(own)
    }

    /// Asks each Connect with a debugging port to close itself, and waits up to
    /// [`GRACEFUL_CLOSE_TIMEOUT`] for it. Whatever is left is terminated afterwards.
    fn close_gracefully(&mut self) {
        let attached = match self.running() {
            Ok(running) => running,
            Err(error) => {
                log::info!("Cannot list Connect before closing it: {error}");
                return;
            }
        };
        for process in attached {
            let Some(port) = process.debugging_port else {
                continue;
            };
            let started = Instant::now();
            let watch = (self.open_watch)(process.pid);
            if let Err(error) = (self.close_browser)(port) {
                log::info!("Connect did not take the request to close: {error}");
                continue;
            }
            let exited = match &watch {
                Some(watch) => watch.has_exited(GRACEFUL_CLOSE_TIMEOUT),
                None => self
                    .system
                    .wait_gone(&[process.pid], GRACEFUL_CLOSE_TIMEOUT)
                    .is_empty(),
            };
            if !exited {
                log::info!("Connect did not close within 3 seconds, so it is terminated");
                continue;
            }
            log::info!("Connect closed by itself");
            // Its helper processes follow it out; they are given the rest of the time.
            let helpers = self.own_processes().unwrap_or_default();
            let remaining = GRACEFUL_CLOSE_TIMEOUT.saturating_sub(started.elapsed());
            self.system.wait_gone(&helpers, remaining);
        }
    }
}

/// The path in a form two spellings of the same file share: links and short names are
/// resolved when the file exists, then case and slashes are made alike.
fn comparable_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    windows_normcase(&resolved.to_string_lossy())
}

impl<S: ProcessSystem> ConnectProcesses for WindowsConnectProcesses<S> {
    fn is_installed(&mut self) -> bool {
        self.exe.as_deref().is_some_and(Path::is_file)
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        let mut found = Vec::new();
        for pid in self.own_processes()? {
            let Some(arguments) = self.system.command_line(pid)? else {
                continue;
            };
            // Chromium's helper processes carry --type=; only the main one owns the port.
            if !arguments
                .iter()
                .any(|argument| argument.starts_with("--type="))
            {
                found.push(ConnectProcess {
                    pid,
                    debugging_port: debugging_port(&arguments),
                });
            }
        }
        Ok(found)
    }

    fn close(&mut self) -> io::Result<()> {
        self.close_gracefully();
        let mut killed = Vec::new();
        for pid in self.own_processes()? {
            match self.system.kill(pid) {
                Ok(true) => killed.push(pid),
                Ok(false) => {}
                Err(error) => {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("Cannot close Connect process {pid}: {error}"),
                    ));
                }
            }
        }
        let alive = self.system.wait_gone(&killed, CLOSE_TIMEOUT);
        if !alive.is_empty() {
            return Err(io::Error::other(format!(
                "Connect is still running: {alive:?}"
            )));
        }
        Ok(())
    }

    fn start(&mut self, debugging_port: u16) -> io::Result<()> {
        let exe = self
            .exe
            .as_deref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))?;
        let directory = exe.parent().unwrap_or(exe);
        let arguments = [format!("{PORT_ARGUMENT}{debugging_port}")];
        (self.launch)(exe, &arguments, directory)
    }

    fn watch(&mut self, pid: u32) -> Option<Box<dyn ExitWatch>> {
        (self.open_watch)(pid)
    }
}

/// What `ntpath.normcase` does: forward slashes become backslashes, then lower case.
pub fn windows_normcase(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub fn debugging_port(arguments: &[String]) -> Option<u16> {
    for argument in arguments {
        let Some(value) = argument.strip_prefix(PORT_ARGUMENT) else {
            continue;
        };
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            return value.parse().ok().filter(|&port| port != 0);
        }
    }
    None
}

pub type Clock = Box<dyn FnMut() -> Duration>;

/// The Connect process found Ready, watched through a held handle until it exits.
struct Watched {
    pid: u32,
    port: u16,
    watch: Box<dyn ExitWatch>,
}

/// Where this tick leads: a Connect to unlock over its port, or a state decided already.
enum Target {
    Attached { pid: u32, port: u16 },
    Settled(State),
}

pub struct ConnectController<P: ConnectProcesses, D: Debugger> {
    processes: P,
    debugger: D,
    clock: Clock,
    restart_spent: bool,
    closed_since: Option<Duration>,
    unreachable_since: Option<Duration>,
    attached_pid: Option<u32>,
    watched: Option<Watched>,
    window_errors: HashMap<String, String>,
    last_debugger_error: Option<String>,
    error_reported: bool,
}

impl<P: ConnectProcesses, D: Debugger> ConnectController<P, D> {
    pub fn new(processes: P, debugger: D) -> Self {
        let started = Instant::now();
        Self::with_clock(processes, debugger, Box::new(move || started.elapsed()))
    }

    pub fn with_clock(processes: P, debugger: D, clock: Clock) -> Self {
        Self {
            processes,
            debugger,
            clock,
            restart_spent: false,
            closed_since: None,
            unreachable_since: None,
            attached_pid: None,
            watched: None,
            window_errors: HashMap::new(),
            last_debugger_error: None,
            error_reported: false,
        }
    }

    pub fn tick(&mut self) -> State {
        let state = self.advance().unwrap_or_else(|error| {
            log::error!("Cannot manage the Connect process: {error}");
            State::Error
        });
        if state != State::Ready {
            self.watched = None;
        }
        state
    }

    pub fn close(&mut self) {
        self.watched = None;
        if let Err(error) = self.processes.close() {
            log::error!("Cannot close Connect: {error}");
        }
    }

    fn advance(&mut self) -> io::Result<State> {
        let target = match self.watched_target() {
            Some(target) => target,
            None => self.listed_target()?,
        };
        let (pid, port) = match target {
            Target::Attached { pid, port } => (pid, port),
            Target::Settled(state) => return Ok(state),
        };
        if self.attached_pid != Some(pid) {
            self.attached_pid = Some(pid);
            self.unreachable_since = None;
        }
        let state = match self.switch_to_bluetooth(port) {
            Ok(state) => state,
            Err(error) => {
                log::debug!("Debugging port {port}: {error}");
                self.last_debugger_error = Some(error.to_string());
                self.unreachable()
            }
        };
        if state == State::Ready {
            self.watch_while_ready(pid, port);
        }
        Ok(state)
    }

    /// The Connect found Ready earlier, while its held handle says it still runs.
    fn watched_target(&mut self) -> Option<Target> {
        let watched = self.watched.as_ref()?;
        if watched.watch.has_exited(Duration::ZERO) {
            self.watched = None;
            return None;
        }
        Some(Target::Attached {
            pid: watched.pid,
            port: watched.port,
        })
    }

    fn listed_target(&mut self) -> io::Result<Target> {
        if !self.processes.is_installed() {
            return Ok(Target::Settled(State::NotInstalled));
        }
        let running = self.processes.running()?;
        if running.is_empty() {
            return Ok(Target::Settled(self.wait_for_launch()));
        }
        self.closed_since = None;
        let attached = running
            .iter()
            .find_map(|found| found.debugging_port.map(|port| (found.pid, port)));
        match attached {
            Some((pid, port)) => Ok(Target::Attached { pid, port }),
            None => self.restart_once().map(Target::Settled),
        }
    }

    fn watch_while_ready(&mut self, pid: u32, port: u16) {
        if self
            .watched
            .as_ref()
            .is_some_and(|watched| watched.pid == pid)
        {
            return;
        }
        self.watched = self
            .processes
            .watch(pid)
            .map(|watch| Watched { pid, port, watch });
    }

    fn wait_for_launch(&mut self) -> State {
        let now = (self.clock)();
        let closed_since = *self.closed_since.get_or_insert(now);
        if now.saturating_sub(closed_since) >= CLOSED_WINDOW {
            self.restart_spent = false;
        }
        State::Waiting
    }

    fn restart_once(&mut self) -> io::Result<State> {
        if self.restart_spent {
            return Ok(State::Error);
        }
        // Spent before trying, so that a failing close or start is not retried forever.
        self.restart_spent = true;
        self.processes.close()?;
        self.processes.start(free_local_port()?)?;
        Ok(State::Waiting)
    }

    /// Unlocks the window holding the toy state; a window that fails is logged and skipped,
    /// so one broken window cannot hold back the others.
    fn switch_to_bluetooth(&mut self, port: u16) -> Result<State, DebuggerError> {
        for page in self.debugger.pages(port)? {
            match self.unlock_window(port, &page) {
                Ok(Some(state)) => {
                    self.window_errors.remove(&page);
                    return Ok(state);
                }
                Ok(None) => {
                    self.window_errors.remove(&page);
                }
                Err(error) => self.report_window_error(page, &error),
            }
        }
        Ok(self.unreachable())
    }

    /// The state when `page` holds the toy state, `None` when it does not.
    fn unlock_window(&mut self, port: u16, page: &str) -> Result<Option<State>, DebuggerError> {
        let toy = self.debugger.evaluate(port, page, READ_TOY_STATE)?;
        if toy.is_null() {
            return Ok(None);
        }
        self.restart_spent = false;
        if self.debugger.evaluate(port, page, UNLOCK_DONGLE_UI)? != Value::Bool(true) {
            return Ok(Some(self.unreachable()));
        }
        self.unreachable_since = None;
        self.error_reported = false;
        if toy.get(1).and_then(Value::as_str) != Some("bluetooth") {
            self.debugger.evaluate(port, page, SWITCH_TO_BLUETOOTH)?;
        }
        if !is_truthy(toy.get(2)) {
            self.debugger.evaluate(port, page, REPAIR_BLUETOOTH)?;
        }
        Ok(Some(State::Ready))
    }

    /// Logs a window's error once, not on every tick it repeats.
    fn report_window_error(&mut self, page: String, error: &DebuggerError) {
        let message = error.to_string();
        self.last_debugger_error = Some(message.clone());
        if self.window_errors.get(&page) != Some(&message) {
            log::info!("Connect window {page} failed: {message}");
            self.window_errors.insert(page, message);
        }
    }

    fn unreachable(&mut self) -> State {
        let now = (self.clock)();
        let since = *self.unreachable_since.get_or_insert(now);
        if now.saturating_sub(since) < STARTUP_WINDOW {
            return State::Waiting;
        }
        if !self.error_reported {
            self.error_reported = true;
            let last = self.last_debugger_error.as_deref().unwrap_or("none");
            log::info!("Connect cannot be unlocked; the last debugging error: {last}");
        }
        State::Error
    }
}

fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(fields)) => !fields.is_empty(),
    }
}
