use std::cell::RefCell;
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use dongleless::app::{
    INSTANCE_MUTEX, LogFile, Logger, Program, claim_single_instance, utc_time, watch,
};
use dongleless::cdp::CdpDebugger;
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
        Duration::ZERO,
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
