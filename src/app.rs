//! The tray program: watch Connect, unlock it and show how it is going.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::cdp::Debugger;
use crate::connect::{ConnectController, ConnectProcesses, State};
use crate::texts::Texts;

pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// `Local\` limits the name to one logon session, so each signed-in user gets an instance.
pub const INSTANCE_MUTEX: &str = "Local\\Dongleless";
pub const LOG_BYTES: u64 = 1_000_000;
const ERROR_ALREADY_EXISTS: u32 = 183;

/// What the tray window hears from the threads behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    State(State),
    UpdateFound,
    /// The update the user picked could not start.
    UpdateFailed,
}

/// What the tray icon is showing the state of.
pub trait Program {
    fn poll(&mut self) -> State;
    /// Closes Connect, so the toy disconnects.
    fn shutdown(&mut self);
}

impl<P: ConnectProcesses, D: Debugger> Program for ConnectController<P, D> {
    fn poll(&mut self) -> State {
        self.tick()
    }

    fn shutdown(&mut self) {
        self.close();
    }
}

struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Polls `program` every `interval`, publishing each change from [`State::Waiting`], until
/// `quit` is heard; then shuts it down. `stop` runs however this ends.
///
/// Polling and shutting down share this thread, so quitting cannot race a Connect restart.
pub fn watch(
    program: &mut impl Program,
    quit: &Receiver<()>,
    interval: Duration,
    mut publish: impl FnMut(State),
    stop: impl FnMut(),
) {
    let _stop = OnDrop(stop);
    let mut shown = State::Waiting;
    loop {
        let state = program.poll();
        if state != shown {
            shown = state;
            publish(state);
        }
        if quit.recv_timeout(interval) != Err(RecvTimeoutError::Timeout) {
            break;
        }
    }
    program.shutdown();
}

/// `true` for the first instance of the session. `create_mutex` creates the named mutex and
/// returns whether it got a handle, with the Windows last error.
pub fn claim_single_instance(create_mutex: impl FnOnce(&str) -> (bool, u32)) -> io::Result<bool> {
    let (created, error) = create_mutex(INSTANCE_MUTEX);
    if !created {
        return Err(io::Error::other(format!(
            "Cannot create the single instance mutex: Windows error {error}"
        )));
    }
    Ok(error != ERROR_ALREADY_EXISTS)
}

/// A tray of this user that may already be running.
pub trait RunningTray {
    /// Asks it to quit, as Quit in its menu would, and returns whether one was running.
    fn close(&mut self) -> bool;
    fn is_open(&mut self) -> bool;
}

/// How long `dongleless --quit` waits for the tray, which closes Connect before it exits.
pub const QUIT_TIMEOUT: Duration = Duration::from_secs(20);
const QUIT_POLL: Duration = Duration::from_millis(100);

/// Closes a running tray and waits up to `timeout` for it to exit, then closes a Connect still
/// running with a debugging port. Returns whether it closed Connect itself.
pub fn quit_running(
    tray: &mut impl RunningTray,
    processes: &mut impl ConnectProcesses,
    timeout: Duration,
) -> io::Result<bool> {
    if tray.close() {
        let deadline = Instant::now() + timeout;
        while tray.is_open() {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "The running Dongleless did not quit",
                ));
            }
            std::thread::sleep(QUIT_POLL.min(timeout));
        }
    }
    close_unlocked_connect(processes)
}

/// Closes Connect when it still runs with a debugging port, as Quit would, and returns
/// whether it did. Closing waits at most [`crate::connect::CLOSE_TIMEOUT`].
pub fn close_unlocked_connect(processes: &mut impl ConnectProcesses) -> io::Result<bool> {
    let unlocked = processes
        .running()?
        .iter()
        .any(|process| process.debugging_port.is_some());
    if unlocked {
        processes.close()?;
    }
    Ok(unlocked)
}

/// The log file, which keeps one older copy once it is full.
pub struct LogFile {
    path: PathBuf,
    file: File,
    limit: u64,
}

impl LogFile {
    /// `Dongleless\dongleless.log` under `local_app_data`.
    pub fn open(local_app_data: &Path, limit: u64) -> io::Result<Self> {
        let folder = local_app_data.join("Dongleless");
        fs::create_dir_all(&folder)?;
        let path = folder.join("dongleless.log");
        let file = append_to(&path)?;
        Ok(Self { path, file, limit })
    }

    pub fn write_line(&mut self, line: &str) -> io::Result<()> {
        let size = self.file.metadata()?.len();
        if size > 0 && size + line.len() as u64 >= self.limit {
            fs::rename(&self.path, self.path.with_extension("log.1"))?;
            self.file = append_to(&self.path)?;
        }
        writeln!(self.file, "{line}")
    }
}

fn append_to(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// Writes to the log file, or to the console without one.
pub struct Logger {
    file: Option<Mutex<LogFile>>,
}

impl Logger {
    /// Falls back to the console when the folder is unknown or cannot be written.
    pub fn new(local_app_data: Option<&Path>) -> Self {
        let file = local_app_data
            .filter(|folder| !folder.as_os_str().is_empty())
            .and_then(|folder| match LogFile::open(folder, LOG_BYTES) {
                Ok(file) => Some(Mutex::new(file)),
                Err(error) => {
                    eprintln!("Cannot write the log under {}: {error}", folder.display());
                    None
                }
            });
        Self { file }
    }

    pub fn writes_to_file(&self) -> bool {
        self.file.is_some()
    }
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let line = format!(
            "{} {} {}: {}",
            utc_time(seconds),
            record.level(),
            record.target(),
            record.args()
        );
        let written = self.file.as_ref().is_some_and(|file| {
            // A panic while logging leaves the file usable.
            let mut file = file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            file.write_line(&line).is_ok()
        });
        if !written {
            // There is no other place left to report a failure to.
            let _ = writeln!(io::stderr(), "{line}");
        }
    }

    fn flush(&self) {}
}

/// `YYYY-MM-DD HH:MM:SSZ` for seconds since 1970.
pub fn utc_time(seconds: u64) -> String {
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's civil_from_days, with years starting in March.
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

/// Runs the tray program until Quit is picked and returns its exit code. With `welcome`, a
/// message tells where the icon is, as after an interactive install.
#[cfg(windows)]
pub fn run(texts: &Texts, welcome: bool) -> i32 {
    match claim_single_instance(crate::win32::shell::create_mutex) {
        Ok(true) => {}
        Ok(false) => return 0,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    }
    start_logging();
    match run_tray(texts, welcome) {
        Ok(()) => 0,
        Err(error) => {
            log::error!("The tray stopped working: {error}");
            1
        }
    }
}

/// `%LOCALAPPDATA%\Dongleless`, which holds the log and the downloaded updates.
#[cfg(windows)]
fn data_folder() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.join("Dongleless"))
}

/// Sends the log to `%LOCALAPPDATA%\Dongleless\dongleless.log`.
#[cfg(windows)]
pub(crate) fn start_logging() {
    let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    static LOGGER: std::sync::OnceLock<Logger> = std::sync::OnceLock::new();
    let logger = LOGGER.get_or_init(|| Logger::new(folder.as_deref()));
    match log::set_logger(logger) {
        Ok(()) => log::set_max_level(log::LevelFilter::Info),
        Err(error) => eprintln!("Cannot start logging: {error}"),
    }
}

#[cfg(windows)]
fn run_tray(texts: &Texts, welcome: bool) -> io::Result<()> {
    use std::sync::mpsc::channel;

    use crate::cdp::CdpDebugger;
    use crate::connect::WindowsConnectProcesses;
    use crate::tray::{Event, Request, Shell, Tray};
    use crate::win32::shell::{Poster, Window};
    use crate::win32::system_processes;

    let tray = Tray::new(texts.clone());
    let (quit_sender, quit) = channel();
    let (notice_sender, notices) = channel();
    // The window does not exist before its handler, so the handler gets its poster later.
    let handler_poster = std::cell::OnceCell::<Poster>::new();
    let update_notices = notice_sender.clone();
    let update_quit = quit_sender.clone();
    let handler = |event: Event, shell: &mut dyn Shell| {
        if event == Event::Refresh {
            for notice in notices.try_iter() {
                match notice {
                    Notice::State(state) => tray.set_state(state),
                    Notice::UpdateFound => tray.offer_update(),
                    Notice::UpdateFailed => tray.update_failed(),
                }
            }
        }
        match tray.handle(event, shell) {
            // A watcher that is gone has already asked the window to stop.
            Some(Request::Quit) => {
                let _ = quit_sender.send(());
            }
            Some(Request::Update) => {
                if let Some(&poster) = handler_poster.get() {
                    start_update(poster, update_notices.clone(), update_quit.clone());
                }
            }
            None => {}
        }
    };
    let window = Window::create(&handler)?;
    let poster = window.poster();
    let _ = handler_poster.set(poster);
    if welcome {
        show_welcome(texts);
    }
    let update_stop = check_for_updates(poster, notice_sender.clone());
    let watcher = std::thread::Builder::new().spawn(move || {
        let processes = WindowsConnectProcesses::from_environment(system_processes());
        let mut connect = ConnectController::new(processes, CdpDebugger);
        let publish = |state| {
            if notice_sender.send(Notice::State(state)).is_ok() {
                poster.refresh();
            }
        };
        watch(&mut connect, &quit, POLL_INTERVAL, publish, || {
            poster.stop()
        });
    })?;
    let pumped = window.run();
    // Without its window the tray cannot be quit, so the watcher is told to finish.
    let _ = quit_sender.send(());
    // A check in progress may wait for the network; the process ends without it.
    drop(update_stop);
    if watcher.join().is_err() {
        log::error!("The watcher of Connect failed");
    }
    pumped
}

/// Shows the welcome message on a thread of its own, so the tray works meanwhile.
#[cfg(windows)]
fn show_welcome(texts: &Texts) {
    let (title, text) = (texts.welcome_title().to_owned(), texts.welcome().to_owned());
    let shown =
        std::thread::Builder::new().spawn(move || crate::win32::shell::show_message(&title, &text));
    if let Err(error) = shown {
        log::error!("Cannot show the welcome message: {error}");
    }
}

/// Checks for updates on a thread of its own until the returned sender is dropped.
#[cfg(windows)]
fn check_for_updates(
    poster: crate::win32::shell::Poster,
    notices: std::sync::mpsc::Sender<Notice>,
) -> Option<std::sync::mpsc::Sender<()>> {
    use crate::update::{current_version, watch, Checker, GithubReleases, CHECK_INTERVAL};

    let Some(folder) = data_folder() else {
        log::info!("Updates are off: LOCALAPPDATA is not set");
        return None;
    };
    // A setup that ran earlier has finished by now.
    crate::update::remove_downloads(&folder);
    let (stop_sender, stop) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        let checker = Checker::new(GithubReleases::new(), current_version(), folder);
        watch(&checker, &stop, CHECK_INTERVAL, |newest| {
            log::info!("Dongleless {newest} is available");
            if notices.send(Notice::UpdateFound).is_ok() {
                poster.refresh();
            }
        });
    });
    match started {
        Ok(_) => Some(stop_sender),
        Err(error) => {
            log::error!("Cannot start checking for updates: {error}");
            None
        }
    }
}

/// Downloads, verifies and starts the setup the user picked on a thread of its own, then quits
/// so the setup can replace Dongleless and start it again. A failure offers the update again.
#[cfg(windows)]
fn start_update(
    poster: crate::win32::shell::Poster,
    notices: std::sync::mpsc::Sender<Notice>,
    quit: std::sync::mpsc::Sender<()>,
) {
    let offer_again = move |error: String| {
        log::error!("{error}");
        if notices.send(Notice::UpdateFailed).is_ok() {
            poster.refresh();
        }
    };
    let retry = offer_again.clone();
    let started = std::thread::Builder::new().spawn(move || {
        let Some(folder) = data_folder() else {
            offer_again("Cannot update: LOCALAPPDATA is not set".to_owned());
            return;
        };
        match crate::update::install_update(&folder) {
            Ok(version) => {
                log::info!("The setup of Dongleless {version} is running");
                // A watcher that is gone has already asked the window to stop.
                let _ = quit.send(());
            }
            Err(error) => offer_again(error),
        }
    });
    if let Err(error) = started {
        retry(format!("Cannot start the update: {error}"));
    }
}

/// Closes a running tray and a Connect left with a debugging port, for the uninstaller.
#[cfg(windows)]
pub fn quit() -> i32 {
    use crate::connect::WindowsConnectProcesses;

    start_logging();
    let mut processes = WindowsConnectProcesses::from_environment(crate::win32::system_processes());
    match quit_running(
        &mut crate::win32::shell::WindowsTray,
        &mut processes,
        QUIT_TIMEOUT,
    ) {
        Ok(closed) => {
            if closed {
                log::info!("Closed Lovense Connect");
            }
            0
        }
        Err(error) => {
            log::error!("Cannot quit Dongleless: {error}");
            1
        }
    }
}

/// Nothing runs outside Windows.
#[cfg(not(windows))]
pub fn quit() -> i32 {
    0
}

/// The tray icon exists only on Windows.
#[cfg(not(windows))]
pub fn run(texts: &Texts, _welcome: bool) -> i32 {
    eprintln!("{}", texts.state_text(State::Error));
    1
}
