//! The tray program: watch Connect, unlock it and show how it is going.

use std::cell::RefCell;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::cdp::{Debugger, DebuggerError};
use crate::connect::{Clock, ConnectController, ConnectProcess, ConnectProcesses, State};
use crate::texts::{LanguageSource, Texts};
use crate::tray::Shell;

pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// A Ready Connect needs less attention, which spares the battery.
pub const READY_INTERVAL: Duration = Duration::from_secs(5);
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
    /// Why the last check failed, when something is known.
    fn last_error(&self) -> Option<String> {
        None
    }
}

impl<P: ConnectProcesses, D: Debugger> Program for ConnectController<P, D> {
    fn poll(&mut self) -> State {
        self.tick()
    }

    fn shutdown(&mut self) {
        self.close();
    }
}

type LastError = Rc<RefCell<Option<String>>>;

/// The processes of Connect, logging each time it is started.
struct LoggedProcesses<P>(P);

impl<P: ConnectProcesses> ConnectProcesses for LoggedProcesses<P> {
    fn is_installed(&mut self) -> bool {
        self.0.is_installed()
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        self.0.running()
    }

    fn close(&mut self) -> io::Result<()> {
        self.0.close()
    }

    fn start(&mut self, debugging_port: u16) -> io::Result<()> {
        log::info!("Starting Lovense Connect with debugging port {debugging_port}");
        self.0.start(debugging_port)
    }
}

/// A debugger that remembers its last failure.
struct RememberingDebugger<D> {
    debugger: D,
    last_error: LastError,
}

impl<D> RememberingDebugger<D> {
    fn remember<T>(&self, result: Result<T, DebuggerError>) -> Result<T, DebuggerError> {
        if let Err(error) = &result {
            self.last_error.replace(Some(error.to_string()));
        }
        result
    }
}

impl<D: Debugger> Debugger for RememberingDebugger<D> {
    fn pages(&mut self, port: u16) -> Result<Vec<String>, DebuggerError> {
        let pages = self.debugger.pages(port);
        self.remember(pages)
    }

    fn evaluate(
        &mut self,
        port: u16,
        page: &str,
        expression: &str,
    ) -> Result<serde_json::Value, DebuggerError> {
        let value = self.debugger.evaluate(port, page, expression);
        self.remember(value)
    }
}

/// A [`ConnectController`] that leaves in the log what explains a failure.
pub struct TracedConnect<P: ConnectProcesses, D: Debugger> {
    controller: ConnectController<LoggedProcesses<P>, RememberingDebugger<D>>,
    last_error: LastError,
}

impl<P: ConnectProcesses, D: Debugger> TracedConnect<P, D> {
    pub fn new(processes: P, debugger: D) -> Self {
        let started = Instant::now();
        Self::with_clock(processes, debugger, Box::new(move || started.elapsed()))
    }

    pub fn with_clock(processes: P, debugger: D, clock: Clock) -> Self {
        let last_error = LastError::default();
        let debugger = RememberingDebugger {
            debugger,
            last_error: Rc::clone(&last_error),
        };
        Self {
            controller: ConnectController::with_clock(LoggedProcesses(processes), debugger, clock),
            last_error,
        }
    }
}

impl<P: ConnectProcesses, D: Debugger> Program for TracedConnect<P, D> {
    fn poll(&mut self) -> State {
        let state = self.controller.poll();
        if state == State::Ready {
            // An error that was overcome would explain nothing later.
            self.last_error.take();
        }
        state
    }

    fn shutdown(&mut self) {
        self.controller.shutdown();
    }

    fn last_error(&self) -> Option<String> {
        self.last_error.borrow().clone()
    }
}

/// How long to wait before the next check of Connect.
pub const fn poll_interval(state: State) -> Duration {
    match state {
        State::Ready => READY_INTERVAL,
        State::Waiting | State::NotInstalled | State::Error => POLL_INTERVAL,
    }
}

struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Polls `program`, waiting `interval` of the state found between checks, publishing each
/// change from [`State::Waiting`], until `quit` is heard, which also ends a wait; then shuts
/// it down. `stop` runs however this ends.
///
/// Polling and shutting down share this thread, so quitting cannot race a Connect restart.
pub fn watch(
    program: &mut impl Program,
    quit: &Receiver<()>,
    mut interval: impl FnMut(State) -> Duration,
    mut publish: impl FnMut(State),
    stop: impl FnMut(),
) {
    let _stop = OnDrop(stop);
    let mut shown = State::Waiting;
    loop {
        let state = program.poll();
        if state != shown {
            log::info!("State: {shown:?} -> {state:?}");
            if state == State::Error
                && let Some(error) = program.last_error()
            {
                log::info!("Last debugging error: {error}");
            }
            shown = state;
            publish(state);
        }
        if quit.recv_timeout(interval(state)) != Err(RecvTimeoutError::Timeout) {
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

/// Tells the user, from the running icon, that Dongleless already runs and where its icon is.
pub fn notify_already_running(texts: &Texts, shell: &mut dyn Shell) {
    let title = texts.get("already-running-title");
    let body = texts.get("already-running-body");
    if !shell.notify(title, body) {
        log::warn!("Cannot show that Dongleless is already running");
    }
}

/// How often a second Dongleless tries to reach the running tray, whose window may still be
/// starting, and how long it waits between tries.
pub const ANNOUNCE_ATTEMPTS: u32 = 10;
pub const ANNOUNCE_PAUSE: Duration = Duration::from_millis(300);

/// Calls `announce` up to `attempts` times, `pause` apart, until it reaches the running tray.
pub fn tell_running_tray(
    mut announce: impl FnMut() -> bool,
    attempts: u32,
    pause: Duration,
) -> bool {
    for attempt in 0..attempts {
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        if announce() {
            return true;
        }
    }
    false
}

/// The welcome message, with where Windows 11 may hide the icon.
pub fn welcome_text(texts: &Texts) -> String {
    format!(
        "{}\n\n{}",
        texts.welcome(),
        texts.get("welcome-overflow-hint")
    )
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
    rotation_failed: bool,
}

impl LogFile {
    /// `Dongleless\dongleless.log` under `local_app_data`.
    pub fn open(local_app_data: &Path, limit: u64) -> io::Result<Self> {
        let folder = local_app_data.join("Dongleless");
        fs::create_dir_all(&folder)?;
        let path = folder.join("dongleless.log");
        let file = append_to(&path)?;
        Ok(Self {
            path,
            file,
            limit,
            rotation_failed: false,
        })
    }

    pub fn write_line(&mut self, line: &str) -> io::Result<()> {
        let size = self.file.metadata()?.len();
        if size > 0 && size + line.len() as u64 >= self.limit {
            self.rotate()?;
        }
        writeln!(self.file, "{line}")
    }

    /// Keeps writing to the full log when it cannot be moved aside, noting that once.
    fn rotate(&mut self) -> io::Result<()> {
        let rotated = fs::rename(&self.path, self.path.with_extension("log.1"))
            .and_then(|()| append_to(&self.path));
        match rotated {
            Ok(file) => {
                self.file = file;
                self.rotation_failed = false;
            }
            Err(error) if !self.rotation_failed => {
                self.rotation_failed = true;
                writeln!(self.file, "Cannot rotate the log: {error}")?;
            }
            Err(_) => {}
        }
        Ok(())
    }
}

fn append_to(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// How many messages are kept until the log is opened.
const EARLY_MESSAGES: usize = 100;

enum Sink {
    /// The log is not open yet.
    Early(Vec<String>),
    File(LogFile),
    Console,
}

/// Writes to the log file, or to the console without one. Until [`Logger::open`], it keeps
/// the messages.
pub struct Logger {
    sink: Mutex<Sink>,
}

/// The logger of this process.
static LOGGER: Logger = Logger::buffered();

impl Logger {
    pub const fn buffered() -> Self {
        Self {
            sink: Mutex::new(Sink::Early(Vec::new())),
        }
    }

    pub fn new(local_app_data: Option<&Path>) -> Self {
        let logger = Self::buffered();
        logger.open(local_app_data);
        logger
    }

    /// Opens the log and writes the messages kept so far. Falls back to the console when the
    /// folder is unknown or cannot be written. Does nothing once open.
    pub fn open(&self, local_app_data: Option<&Path>) {
        let mut sink = self.sink();
        let Sink::Early(early) = &mut *sink else {
            return;
        };
        let early = std::mem::take(early);
        let file = local_app_data
            .filter(|folder| !folder.as_os_str().is_empty())
            .and_then(|folder| match LogFile::open(folder, LOG_BYTES) {
                Ok(file) => Some(file),
                Err(error) => {
                    // There is no log to report this to.
                    let _ = writeln!(
                        io::stderr(),
                        "Cannot write the log under {}: {error}",
                        folder.display()
                    );
                    None
                }
            });
        *sink = file.map_or(Sink::Console, Sink::File);
        for line in early {
            write_to(&mut sink, line);
        }
    }

    pub fn writes_to_file(&self) -> bool {
        matches!(*self.sink(), Sink::File(_))
    }

    fn sink(&self) -> MutexGuard<'_, Sink> {
        // A panic while logging leaves the sink usable.
        self.sink
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn write_to(sink: &mut Sink, line: String) {
    let written = match sink {
        Sink::Early(early) => {
            if early.len() < EARLY_MESSAGES {
                early.push(line);
            }
            return;
        }
        Sink::File(file) => file.write_line(&line).is_ok(),
        Sink::Console => false,
    };
    if !written {
        // There is no other place left to report a failure to.
        let _ = writeln!(io::stderr(), "{line}");
    }
}

/// Starts keeping messages, so those from before the log opens are not lost.
pub fn init_logging() {
    match log::set_logger(&LOGGER) {
        Ok(()) => log::set_max_level(log::LevelFilter::Info),
        Err(error) => eprintln!("Cannot start logging: {error}"),
    }
}

/// The first line of each run of the tray.
pub fn startup_line(
    version: &str,
    language: &str,
    source: LanguageSource,
    windows_build: u32,
) -> String {
    let source = match source {
        LanguageSource::Chosen => "chosen",
        LanguageSource::Windows => "Windows",
    };
    format!(
        "Dongleless {version} started, language {language} ({source}), \
         Windows build {windows_build}"
    )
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
        write_to(&mut self.sink(), line);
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
        Ok(false) => {
            let tray = crate::win32::shell::WindowsTray;
            let told = tell_running_tray(
                || tray.announce_second_instance(),
                ANNOUNCE_ATTEMPTS,
                ANNOUNCE_PAUSE,
            );
            if !told {
                eprintln!("Dongleless is already running");
            }
            return 0;
        }
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    }
    start_logging();
    log_start();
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
    LOGGER.open(folder.as_deref());
}

#[cfg(windows)]
fn log_start() {
    let (language, source) = crate::texts::user_language();
    let line = startup_line(
        env!("CARGO_PKG_VERSION"),
        language,
        source,
        crate::win32::shell::windows_build(),
    );
    log::info!("{line}");
}

#[cfg(windows)]
fn run_tray(texts: &Texts, welcome: bool) -> io::Result<()> {
    use std::sync::mpsc::channel;

    use crate::cdp::CdpDebugger;
    use crate::connect::WindowsConnectProcesses;
    use crate::tray::{Event, Request, Shell, Tray};
    use crate::win32::shell::{Poster, Window};
    use crate::win32::system_processes;

    if let Err(error) = crate::win32::set_efficiency_mode() {
        log::warn!("Cannot use efficiency mode: {error}");
    }
    let tray = Tray::new(*texts);
    let (language, source) = crate::texts::user_language();
    let chosen = (source == LanguageSource::Chosen).then_some(language);
    tray.use_texts(*texts, chosen);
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
        if event == Event::SecondInstance {
            notify_already_running(&tray.texts(), shell);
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
            Some(Request::Language(choice)) => {
                // The pick still applies to this run when it cannot be saved.
                let texts = Texts::for_choice(choice);
                let save = crate::win32::shell::save_language;
                if let Err(error) = tray.apply_language(choice, texts, save, shell) {
                    log::error!("Cannot save the Language choice: {error}");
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
        let mut connect = TracedConnect::new(processes, CdpDebugger);
        let publish = |state| {
            if notice_sender.send(Notice::State(state)).is_ok() {
                poster.refresh();
            }
        };
        watch(&mut connect, &quit, poll_interval, publish, || {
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
    let (title, text) = (texts.welcome_title().to_owned(), welcome_text(texts));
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
    use crate::update::{Checker, GithubReleases, Schedule, current_version, watch};

    let Some(folder) = data_folder() else {
        log::info!("Updates are off: LOCALAPPDATA is not set");
        return None;
    };
    // A setup that ran earlier has finished by now.
    crate::update::remove_downloads(&folder);
    let (stop_sender, stop) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        let checker = Checker::new(GithubReleases::new(), current_version(), folder);
        let wait = |delay| stop.recv_timeout(delay) == Err(RecvTimeoutError::Timeout);
        watch(&checker, &Schedule::STANDARD, wait, |newest| {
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
            Ok(installed) => {
                // The setup stays locked against changes until this process exits.
                let version = installed.keep_until_exit();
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
