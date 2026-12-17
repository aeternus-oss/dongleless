use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use dongleless::app::{
    Diagnosed, INSTANCE_MUTEX, LogFile, Logger, Program, claim_single_instance, poll_interval,
    startup_line, utc_time, watch,
};
use dongleless::cdp::{CdpDebugger, Debugger, DebuggerError};
use dongleless::connect::{ConnectController, ConnectProcess, ConnectProcesses, State};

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

thread_local! {
    static LOGGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Keeps what each test's thread logs.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let line = record.args().to_string();
            LOGGED.with_borrow_mut(|lines| lines.push(line));
        }
    }

    fn flush(&self) {}
}

fn logged(work: impl FnOnce()) -> Vec<String> {
    static CAPTURE: Once = Once::new();
    CAPTURE.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Info);
    });
    LOGGED.take();
    work();
    LOGGED.take()
}

/// Fails every check the way an unreachable Connect does.
struct Unreachable<'a> {
    states: Vec<State>,
    quit: Sender<()>,
    intervals: &'a RefCell<Vec<State>>,
}

impl Program for Unreachable<'_> {
    fn poll(&mut self) -> State {
        let state = self.states.remove(0);
        if self.states.is_empty() {
            self.quit.send(()).unwrap();
        }
        state
    }

    fn shutdown(&mut self) {}

    fn last_error(&self) -> Option<String> {
        Some("Cannot list windows: refused".to_owned())
    }
}

#[test]
fn every_change_of_state_is_logged_with_the_last_error_when_it_becomes_error() {
    let (sender, quit) = channel();
    let intervals = RefCell::new(Vec::new());
    let mut program = Unreachable {
        states: vec![State::Waiting, State::Ready, State::Error, State::Error],
        quit: sender,
        intervals: &intervals,
    };
    let checked = program.intervals;

    let lines = logged(|| {
        watch(
            &mut program,
            &quit,
            |state| {
                checked.borrow_mut().push(state);
                Duration::ZERO
            },
            |_| {},
            || {},
        )
    });

    assert_eq!(
        lines,
        [
            "State: Ready",
            "State: Error",
            "Last debugging port error: Cannot list windows: refused",
        ]
    );
    assert_eq!(
        *intervals.borrow(),
        [State::Waiting, State::Ready, State::Error, State::Error]
    );
}

#[test]
fn connect_is_checked_every_5_seconds_while_ready_and_every_second_otherwise() {
    assert_eq!(poll_interval(State::Ready), Duration::from_secs(5));
    for state in [State::Waiting, State::NotInstalled, State::Error] {
        assert_eq!(poll_interval(state), Duration::from_secs(1));
    }
}

#[test]
fn quit_is_noticed_during_a_long_wait() {
    let (sender, quit) = channel();
    let events = RefCell::new(Vec::new());
    let mut program = ScriptedProgram {
        states: vec![State::Ready, State::Ready],
        quit: sender.clone(),
        events: &events,
        failing_shutdown: false,
    };
    // The script never reaches its end, so only the other thread quits.
    let started = Instant::now();
    let asked = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        sender.send(()).unwrap();
    });

    watch(
        &mut program,
        &quit,
        |_| Duration::from_secs(30),
        |_| {},
        || {},
    );

    asked.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(*events.borrow(), ["check finished", "shut down"]);
}

/// Connect running with or without its debugging port.
struct RunningConnect(Option<u16>);

impl ConnectProcesses for RunningConnect {
    fn is_installed(&mut self) -> bool {
        true
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        Ok(vec![ConnectProcess {
            pid: 7,
            debugging_port: self.0,
        }])
    }

    fn close(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn start(&mut self, debugging_port: u16) -> io::Result<()> {
        self.0 = Some(debugging_port);
        Ok(())
    }
}

/// A port that refuses until told otherwise, with no window behind it.
struct Refusing<'a>(&'a Cell<bool>);

impl Debugger for Refusing<'_> {
    fn pages(&mut self, _port: u16) -> Result<Vec<String>, DebuggerError> {
        if self.0.get() {
            return Err(DebuggerError("Cannot list windows: refused".to_owned()));
        }
        Ok(Vec::new())
    }

    fn evaluate(&mut self, _: u16, _: &str, _: &str) -> Result<serde_json::Value, DebuggerError> {
        unreachable!("there is no window")
    }
}

#[test]
fn a_restart_of_connect_is_logged_and_its_debugging_error_is_kept_for_one_check() {
    let refusing = Cell::new(true);
    let mut program = Diagnosed::new(RunningConnect(None), Refusing(&refusing));

    let lines = logged(|| {
        program.poll();
    });
    assert!(
        lines[0].starts_with("Restarting Lovense Connect with debugging port "),
        "{lines:?}"
    );
    assert_eq!(program.last_error(), None);

    program.poll();
    assert_eq!(
        program.last_error().as_deref(),
        Some("Cannot list windows: refused")
    );

    refusing.set(false);
    program.poll();
    assert_eq!(program.last_error(), None);
}

#[test]
fn messages_from_before_the_log_opens_are_kept() {
    let root = tempfile::tempdir().unwrap();
    let logger = Logger::buffering();
    let say = |text: &str| {
        log::Log::log(
            &logger,
            &log::Record::builder()
                .level(log::Level::Warn)
                .args(format_args!("{text}"))
                .build(),
        );
    };

    say("early");
    assert!(!logger.writes_to_file());
    logger.open(Some(root.path()));
    say("late");

    let written = fs::read_to_string(root.path().join("Dongleless/dongleless.log")).unwrap();
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines.len(), 2, "{written}");
    assert!(lines[0].ends_with("early"), "{written}");
    assert!(lines[1].ends_with("late"), "{written}");
}

#[test]
fn a_log_that_cannot_be_rotated_keeps_being_written() {
    let root = tempfile::tempdir().unwrap();
    let mut log = LogFile::open(root.path(), 12).unwrap();
    let folder = root.path().join("Dongleless");
    fs::create_dir_all(folder.join("dongleless.log.1").join("in the way")).unwrap();

    for line in ["first line", "second line", "third line"] {
        log.write_line(line).unwrap();
    }

    let written = fs::read_to_string(folder.join("dongleless.log")).unwrap();
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines.len(), 4, "{written}");
    assert!(lines[1].starts_with("Cannot rotate the log: "), "{written}");
    assert_eq!(
        [lines[0], lines[2], lines[3]],
        ["first line", "second line", "third line"]
    );
}

#[test]
fn the_log_starts_with_the_version_language_and_windows_build() {
    let languages = ["pt-PT".to_owned(), "en-US".to_owned()];

    assert_eq!(
        startup_line("1.2.3", &languages, Some(22631)),
        "Dongleless 1.2.3, language pt-BR (Windows: pt-PT, en-US), Windows build 22631"
    );
    assert_eq!(
        startup_line("1.2.3", &[], None),
        "Dongleless 1.2.3, language en (Windows: unknown), Windows build unknown"
    );
}
