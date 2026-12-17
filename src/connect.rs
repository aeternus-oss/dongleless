//! Keep Lovense Connect reachable over a local debugging port.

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
/// Returns false until Connect's interface exists.
pub const REPAIR_BLUETOOTH: &str = r#"(function(){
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
Object.keys(hy.toy.toys).forEach(function(id){
var toy=hy.toy.toys[id],now=[toy.status,toy.select,toy.battery].join("|");
if(seen[id]===now||!store.state.toys[id])return;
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
}

pub fn free_local_port() -> io::Result<u16> {
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(probe.local_addr()?.port())
}

pub type Launcher = Box<dyn FnMut(&Path, &[String], &Path) -> io::Result<()>>;

/// The per-user install of Connect and its processes. Never writes to its folder.
pub struct WindowsConnectProcesses<S: ProcessSystem> {
    exe: Option<PathBuf>,
    system: S,
    launch: Launcher,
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
        }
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
        let expected = windows_normcase(&exe.to_string_lossy());
        let wanted_name = CONNECT_IMAGE_NAME.to_lowercase();
        let mut own = Vec::new();
        for process in self.system.list_processes()? {
            if process.name.to_lowercase() != wanted_name {
                continue;
            }
            let path = self.system.image_path(process.pid);
            if path.is_some_and(|path| windows_normcase(&path) == expected) {
                own.push(process.pid);
            }
        }
        Ok(own)
    }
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

pub struct ConnectController<P: ConnectProcesses, D: Debugger> {
    processes: P,
    debugger: D,
    clock: Clock,
    restart_spent: bool,
    closed_since: Option<Duration>,
    unreachable_since: Option<Duration>,
    attached_pid: Option<u32>,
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
        }
    }

    pub fn tick(&mut self) -> State {
        self.advance().unwrap_or_else(|error| {
            log::error!("Cannot manage the Connect process: {error}");
            State::Error
        })
    }

    pub fn close(&mut self) {
        if let Err(error) = self.processes.close() {
            log::error!("Cannot close Connect: {error}");
        }
    }

    fn advance(&mut self) -> io::Result<State> {
        if !self.processes.is_installed() {
            return Ok(State::NotInstalled);
        }
        let running = self.processes.running()?;
        if running.is_empty() {
            return Ok(self.wait_for_launch());
        }
        self.closed_since = None;
        let attached = running
            .iter()
            .find_map(|found| found.debugging_port.map(|port| (found.pid, port)));
        let Some((pid, port)) = attached else {
            return self.restart_once();
        };
        if self.attached_pid != Some(pid) {
            self.attached_pid = Some(pid);
            self.unreachable_since = None;
        }
        match self.switch_to_bluetooth(port) {
            Ok(state) => Ok(state),
            Err(error) => {
                log::debug!("Debugging port {port}: {error}");
                Ok(self.unreachable())
            }
        }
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

    fn switch_to_bluetooth(&mut self, port: u16) -> Result<State, DebuggerError> {
        for page in self.debugger.pages(port)? {
            let toy = self.debugger.evaluate(port, &page, READ_TOY_STATE)?;
            if toy.is_null() {
                continue;
            }
            self.restart_spent = false;
            if self.debugger.evaluate(port, &page, UNLOCK_DONGLE_UI)? != Value::Bool(true) {
                return Ok(self.unreachable());
            }
            self.unreachable_since = None;
            if toy.get(1).and_then(Value::as_str) != Some("bluetooth") {
                self.debugger.evaluate(port, &page, SWITCH_TO_BLUETOOTH)?;
            }
            if !is_truthy(toy.get(2)) {
                self.debugger.evaluate(port, &page, REPAIR_BLUETOOTH)?;
            }
            return Ok(State::Ready);
        }
        Ok(self.unreachable())
    }

    fn unreachable(&mut self) -> State {
        let now = (self.clock)();
        let since = *self.unreachable_since.get_or_insert(now);
        if now.saturating_sub(since) >= STARTUP_WINDOW {
            State::Error
        } else {
            State::Waiting
        }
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
