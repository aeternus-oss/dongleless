use std::cell::RefCell;
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use dongleless::app::{
    INSTANCE_MUTEX, LogFile, Logger, Program, TracedConnect, claim_single_instance,
    notify_already_running, poll_interval, startup_line, tell_running_tray, utc_time, watch,
    welcome_text,
};
use dongleless::cdp::{CdpDebugger, Debugger, DebuggerError};
use dongleless::connect::{ConnectController, ConnectProcess, ConnectProcesses, State};
use dongleless::texts::{LanguageSource, Texts};
use dongleless::tray::{Action, Choice, Menu, Shell};

struct FakeConnect<'a> {
    installed: bool,
    failing: bool,
    events: &'a RefCell<Vec<&'static str>>,
}

impl ConnectProcesses for FakeConnect<'_> {
    fn is_installed(&mut self) -> bool {
        self.events.borrow_mut().push("tick");
        self.installed
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        if self.failing {
            return Err(io::Error::other("processes unavailable"));
        }
        Ok(Vec::new())
    }

    fn close(&mut self) -> io::Result<()> {
        self.events.borrow_mut().push("close connect");
        Ok(())
    }

    fn start(&mut self, _debugging_port: u16) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_program_polls_connect_and_closes_it_on_shutdown() {
    for (installed, failing, state) in [
        (false, false, State::NotInstalled),
        (true, false, State::Waiting),
        (true, true, State::Error),
    ] {
        let events = RefCell::new(Vec::new());
        let processes = FakeConnect {
            installed,
            failing,
            events: &events,
        };
        let mut program = ConnectController::new(processes, CdpDebugger);

        assert_eq!(program.poll(), state);
        assert_eq!(program.poll(), state);
        program.shutdown();

        assert_eq!(*events.borrow(), ["tick", "tick", "close connect"]);
    }
}

/// Reports the given states in turn, then lets the user pick Quit.
struct ScriptedProgram<'a> {
    states: Vec<State>,
    quit: Sender<()>,
    events: &'a RefCell<Vec<String>>,
    failing_shutdown: bool,
}

impl Program for ScriptedProgram<'_> {
    fn poll(&mut self) -> State {
        let state = self.states.remove(0);
        if self.states.is_empty() {
            self.quit.send(()).unwrap();
        }
        self.events.borrow_mut().push("check finished".to_owned());
        state
    }

    fn shutdown(&mut self) {
        assert!(!self.failing_shutdown, "cannot close");
        self.events.borrow_mut().push("shut down".to_owned());
    }
}

fn run_script(states: &[State], failing_shutdown: bool, events: &RefCell<Vec<String>>) {
    let (sender, quit) = channel();
    let mut program = ScriptedProgram {
        states: states.to_vec(),
        quit: sender,
        events,
        failing_shutdown,
    };
    watch(
        &mut program,
        &quit,
        |_| Duration::ZERO,
        |state| events.borrow_mut().push(format!("show {state:?}")),
        || events.borrow_mut().push("stop".to_owned()),
    );
}

#[test]
fn each_change_of_state_is_shown_and_quit_shuts_down_before_the_icon_goes() {
    let events = RefCell::new(Vec::new());

    run_script(
        &[State::Waiting, State::Ready, State::Ready],
        false,
        &events,
    );

    assert_eq!(
        *events.borrow(),
        [
            "check finished",
            "check finished",
            "show Ready",
            "check finished",
            "shut down",
            "stop",
        ]
    );
}

#[test]
fn the_icon_is_removed_even_when_shutting_down_fails() {
    let events = RefCell::new(Vec::new());

    let failed = catch_unwind(AssertUnwindSafe(|| {
        run_script(&[State::Waiting], true, &events)
    }));

    assert!(failed.is_err());
    assert_eq!(*events.borrow(), ["check finished", "stop"]);
}

#[test]
fn only_the_first_instance_of_the_session_claims_it() {
    assert_eq!(INSTANCE_MUTEX, "Local\\Dongleless");
    for (last_error, first) in [(0, true), (183, false)] {
        let claimed = claim_single_instance(|name| {
            assert_eq!(name, INSTANCE_MUTEX);
            (true, last_error)
        });
        assert_eq!(claimed.unwrap(), first);
    }
}

#[test]
fn a_mutex_that_cannot_be_created_is_reported() {
    assert!(claim_single_instance(|_| (false, 5)).is_err());
}

#[test]
fn the_log_goes_to_the_users_folder_even_with_non_ascii_names() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("José Núñez").join("AppData Local");

    LogFile::open(&folder, 1000)
        .unwrap()
        .write_line("señal")
        .unwrap();

    let log = folder.join("Dongleless").join("dongleless.log");
    assert_eq!(fs::read_to_string(log).unwrap(), "señal\n");
}

#[test]
fn a_full_log_keeps_one_older_copy() {
    let root = tempfile::tempdir().unwrap();
    let mut log = LogFile::open(root.path(), 12).unwrap();

    for line in ["first line", "second line", "third line"] {
        log.write_line(line).unwrap();
    }

    let folder = root.path().join("Dongleless");
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!(read("dongleless.log"), "third line\n");
    assert_eq!(read("dongleless.log.1"), "second line\n");
}

#[test]
fn without_a_writable_folder_the_log_falls_back_to_the_console() {
    let root = tempfile::tempdir().unwrap();
    let blocker = root.path().join("file");
    fs::write(&blocker, "").unwrap();

    assert!(!Logger::new(Some(&blocker)).writes_to_file());
    assert!(!Logger::new(None).writes_to_file());
    assert!(Logger::new(Some(root.path())).writes_to_file());
}

#[test]
fn a_log_time_is_written_in_utc() {
    assert_eq!(utc_time(0), "1970-01-01 00:00:00Z");
    assert_eq!(utc_time(951_827_696), "2000-02-29 12:34:56Z");
}

#[test]
fn a_ready_connect_is_checked_every_five_seconds_and_otherwise_every_second() {
    assert_eq!(poll_interval(State::Ready), Duration::from_secs(5));
    for state in [State::Waiting, State::NotInstalled, State::Error] {
        assert_eq!(poll_interval(state), Duration::from_secs(1));
    }
}

#[test]
fn the_wait_before_the_next_check_follows_the_state_just_found() {
    let events = RefCell::new(Vec::new());
    let (sender, quit) = channel();
    let mut program = ScriptedProgram {
        states: vec![State::Waiting, State::Ready, State::Ready],
        quit: sender,
        events: &events,
        failing_shutdown: false,
    };
    let mut asked = Vec::new();

    watch(
        &mut program,
        &quit,
        |state| {
            asked.push(state);
            Duration::ZERO
        },
        |_| {},
        || {},
    );

    assert_eq!(asked, [State::Waiting, State::Ready, State::Ready]);
}

#[test]
fn quitting_interrupts_a_long_wait() {
    let events = RefCell::new(Vec::new());
    let (sender, quit) = channel();
    let (unused, _) = channel();
    let mut program = ScriptedProgram {
        states: vec![State::Ready, State::Ready],
        quit: unused,
        events: &events,
        failing_shutdown: false,
    };
    let asker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        sender.send(()).unwrap();
    });
    let started = std::time::Instant::now();

    watch(
        &mut program,
        &quit,
        |_| Duration::from_secs(60),
        |_| {},
        || {},
    );

    asker.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_start_is_recorded_with_version_language_and_windows_build() {
    assert_eq!(
        startup_line("0.6.0", "es", LanguageSource::Chosen, 22631),
        "Dongleless 0.6.0 started, language es (chosen), Windows build 22631"
    );
    assert_eq!(
        startup_line("0.6.0", "en", LanguageSource::Windows, 22631),
        "Dongleless 0.6.0 started, language en (Windows), Windows build 22631"
    );
}

#[test]
fn messages_from_before_logging_starts_reach_the_file() {
    let root = tempfile::tempdir().unwrap();
    let logger = Logger::buffered();
    let record = |message| {
        log::Log::log(
            &logger,
            &log::Record::builder()
                .args(format_args!("{message}"))
                .level(log::Level::Warn)
                .build(),
        )
    };
    record("early");

    logger.open(Some(root.path()));

    let log = fs::read_to_string(root.path().join("Dongleless/dongleless.log")).unwrap();
    assert!(log.contains("WARN : early"), "{log}");
}

#[test]
fn a_log_that_cannot_be_rotated_keeps_being_written() {
    let root = tempfile::tempdir().unwrap();
    let mut log = LogFile::open(root.path(), 12).unwrap();
    let folder = root.path().join("Dongleless");
    fs::create_dir_all(folder.join("dongleless.log.1/in the way")).unwrap();

    for line in ["first line", "second line", "third line"] {
        log.write_line(line).unwrap();
    }

    let written = fs::read_to_string(folder.join("dongleless.log")).unwrap();
    for line in [
        "first line",
        "second line",
        "third line",
        "Cannot rotate the log",
    ] {
        assert!(written.contains(line), "{written}");
    }
    assert_eq!(written.matches("Cannot rotate").count(), 1);
}

/// A Connect with a debugging port that answers nothing.
struct UnreachableConnect {
    running: bool,
}

impl ConnectProcesses for UnreachableConnect {
    fn is_installed(&mut self) -> bool {
        true
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        let debugging_port = self.running.then_some(9222);
        self.running = true;
        Ok(vec![ConnectProcess {
            pid: 7,
            debugging_port,
        }])
    }

    fn close(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn start(&mut self, _debugging_port: u16) -> io::Result<()> {
        Ok(())
    }
}

struct RefusedDebugger;

impl Debugger for RefusedDebugger {
    fn pages(&mut self, _port: u16) -> Result<Vec<String>, DebuggerError> {
        Err(DebuggerError("Cannot list windows: refused".to_owned()))
    }

    fn evaluate(&mut self, _: u16, _: &str, _: &str) -> Result<serde_json::Value, DebuggerError> {
        unreachable!("no window was listed")
    }
}

/// Quits once the state is Error.
struct UntilError<P>(P, Sender<()>);

impl<P: Program> Program for UntilError<P> {
    fn poll(&mut self) -> State {
        let state = self.0.poll();
        if state == State::Error {
            self.1.send(()).unwrap();
        }
        state
    }

    fn shutdown(&mut self) {}

    fn last_error(&self) -> Option<String> {
        self.0.last_error()
    }
}

#[test]
fn an_error_after_cdp_failures_leaves_the_restart_state_and_last_error_in_the_log() {
    let root = tempfile::tempdir().unwrap();
    let logger: &'static Logger = Box::leak(Box::new(Logger::new(Some(root.path()))));
    log::set_logger(logger).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let mut seconds = 0;
    let clock = Box::new(move || {
        seconds += 60;
        Duration::from_secs(seconds)
    });
    let program = TracedConnect::with_clock(
        UnreachableConnect { running: false },
        RefusedDebugger,
        clock,
    );
    let (sender, quit) = channel();

    watch(
        &mut UntilError(program, sender),
        &quit,
        |_| Duration::ZERO,
        |_| {},
        || {},
    );

    let log = fs::read_to_string(root.path().join("Dongleless/dongleless.log")).unwrap();
    for expected in [
        "INFO dongleless::app: Starting Lovense Connect with debugging port",
        "INFO dongleless::app: State: Waiting -> Error",
        "INFO dongleless::app: Last debugging error: Cannot list windows: refused",
    ] {
        assert!(log.contains(expected), "{expected}\n{log}");
    }
}

/// Records the notifications shown from the icon.
#[derive(Default)]
struct NotifyingShell {
    notifications: Vec<(String, String)>,
}

impl Shell for NotifyingShell {
    fn icon_size(&self) -> u32 {
        16
    }

    fn show_icon(&mut self, _action: Action, _image: &[u8], _tooltip: &str) -> bool {
        true
    }

    fn retry_after(&mut self, _delay: Duration) {}

    fn notify(&mut self, title: &str, body: &str) -> bool {
        self.notifications.push((title.to_owned(), body.to_owned()));
        true
    }

    fn remove(&mut self) {}

    fn pick(&mut self, _menu: &Menu<'_>) -> Option<Choice> {
        None
    }
}

#[test]
fn a_second_launch_shows_where_the_running_icon_is_in_the_users_language() {
    for (language, title, body) in [
        (
            "en",
            "Dongleless is already running",
            "Find its icon next to the clock, or under ^.",
        ),
        (
            "es",
            Texts::load("es").get("already-running-title"),
            Texts::load("es").get("already-running-body"),
        ),
    ] {
        let mut shell = NotifyingShell::default();

        notify_already_running(&Texts::load(language), &mut shell);

        assert_eq!(
            shell.notifications,
            [(title.to_owned(), body.to_owned())],
            "{language}"
        );
        assert!(body.contains('^'), "{language}");
    }
}

#[test]
fn a_second_launch_tells_the_running_tray_and_waits_briefly_for_its_window() {
    let mut attempts = 0;
    assert!(tell_running_tray(
        || {
            attempts += 1;
            attempts == 3
        },
        5,
        Duration::ZERO
    ));
    assert_eq!(attempts, 3);

    let mut attempts = 0;
    assert!(!tell_running_tray(
        || {
            attempts += 1;
            false
        },
        5,
        Duration::ZERO
    ));
    assert_eq!(attempts, 5);
}

#[test]
fn the_welcome_tells_where_windows_11_hides_the_icon() {
    for language in ["en", "es", "de", "pt-BR", "ja", "zh-Hans"] {
        let texts = Texts::load(language);

        let text = welcome_text(&texts);

        assert!(text.starts_with(texts.welcome()), "{language}");
        assert!(
            text.contains(texts.get("welcome-overflow-hint")),
            "{language}"
        );
        assert!(text.contains('^'), "{language}");
    }
}
