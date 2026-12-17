//! `dongleless --quit`, which the uninstaller and the setup run before replacing files.

use std::io;
use std::time::Duration;

use dongleless::app::{close_unlocked_connect, quit_running, RunningTray, QUIT_TIMEOUT};
use dongleless::connect::{ConnectProcess, ConnectProcesses};

/// Connect's processes as `--quit` finds them.
struct FakeConnect {
    running: Result<Vec<ConnectProcess>, ()>,
    closes: usize,
    close_fails: bool,
}

impl FakeConnect {
    fn with(running: Vec<ConnectProcess>) -> Self {
        Self {
            running: Ok(running),
            closes: 0,
            close_fails: false,
        }
    }
}

impl ConnectProcesses for FakeConnect {
    fn is_installed(&mut self) -> bool {
        true
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        self.running
            .clone()
            .map_err(|()| io::Error::other("cannot list processes"))
    }

    fn close(&mut self) -> io::Result<()> {
        self.closes += 1;
        if self.close_fails {
            return Err(io::Error::other("Connect is still running"));
        }
        Ok(())
    }

    fn start(&mut self, _debugging_port: u16) -> io::Result<()> {
        panic!("quitting never starts Connect");
    }
}

fn connect(debugging_port: Option<u16>) -> ConnectProcess {
    ConnectProcess {
        pid: 7,
        debugging_port,
    }
}

/// A tray that stays open for a number of checks after it is asked to close.
struct FakeTray {
    running: bool,
    closes: usize,
    open_checks_left: usize,
}

impl FakeTray {
    fn running_for(open_checks: usize) -> Self {
        Self {
            running: true,
            closes: 0,
            open_checks_left: open_checks,
        }
    }

    fn absent() -> Self {
        Self {
            running: false,
            closes: 0,
            open_checks_left: 0,
        }
    }
}

impl RunningTray for FakeTray {
    fn close(&mut self) -> bool {
        self.closes += 1;
        self.running
    }

    fn is_open(&mut self) -> bool {
        if self.open_checks_left == 0 {
            return false;
        }
        self.open_checks_left -= 1;
        true
    }
}

#[test]
fn quitting_closes_connect_left_open_with_its_debugging_port() {
    let mut processes = FakeConnect::with(vec![connect(Some(9222))]);

    assert!(close_unlocked_connect(&mut processes).unwrap());
    assert_eq!(processes.closes, 1);
}

#[test]
fn quitting_leaves_connect_alone_when_it_has_no_debugging_port() {
    for running in [vec![], vec![connect(None)]] {
        let mut processes = FakeConnect::with(running);

        assert!(!close_unlocked_connect(&mut processes).unwrap());
        assert_eq!(processes.closes, 0);
    }
}

#[test]
fn quitting_reports_a_connect_it_cannot_list_or_close() {
    let mut unlisted = FakeConnect::with(vec![]);
    unlisted.running = Err(());
    assert!(close_unlocked_connect(&mut unlisted).is_err());

    let mut stuck = FakeConnect::with(vec![connect(Some(9222))]);
    stuck.close_fails = true;
    assert!(close_unlocked_connect(&mut stuck).is_err());
}

#[test]
fn quitting_waits_for_the_tray_then_closes_an_unlocked_connect() {
    let mut tray = FakeTray::running_for(2);
    let mut processes = FakeConnect::with(vec![connect(Some(9222))]);

    assert!(quit_running(&mut tray, &mut processes, QUIT_TIMEOUT).unwrap());
    assert_eq!(tray.closes, 1);
    assert_eq!(tray.open_checks_left, 0);
    assert_eq!(processes.closes, 1);
}

#[test]
fn quitting_without_a_tray_still_closes_an_unlocked_connect() {
    let mut tray = FakeTray::absent();
    let mut processes = FakeConnect::with(vec![connect(Some(9222))]);

    assert!(quit_running(&mut tray, &mut processes, QUIT_TIMEOUT).unwrap());
    assert_eq!(processes.closes, 1);
}

#[test]
fn a_tray_that_never_quits_is_an_error_and_connect_is_left_to_it() {
    let mut tray = FakeTray::running_for(usize::MAX);
    let mut processes = FakeConnect::with(vec![connect(Some(9222))]);

    let error = quit_running(&mut tray, &mut processes, Duration::from_millis(30)).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert_eq!(processes.closes, 0);
}
