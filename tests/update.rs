use std::cell::Cell;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

use dongleless::connect::{ConnectProcess, ConnectProcesses};
use dongleless::update::{
    close_unlocked_connect, run_command, watch, Checker, ReleaseSource, Version, CHECK_INTERVAL,
    REPOSITORY, RUN_KEY, RUN_VALUE,
};

/// A release source that answers from a script and counts what it is asked.
#[derive(Default)]
struct FakeSource {
    answers: std::sync::Mutex<Vec<Result<Option<&'static str>, String>>>,
    checks: std::sync::atomic::AtomicUsize,
    applied: std::sync::atomic::AtomicUsize,
}

impl FakeSource {
    fn answering(answers: Vec<Result<Option<&'static str>, String>>) -> Self {
        Self {
            answers: std::sync::Mutex::new(answers),
            ..Self::default()
        }
    }

    fn checks(&self) -> usize {
        self.checks.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn applied(&self) -> usize {
        self.applied.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl ReleaseSource for &FakeSource {
    fn newest(&self) -> Result<Option<Version>, String> {
        self.checks
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut answers = self.answers.lock().unwrap();
        let answer = if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers.first().cloned().unwrap_or(Ok(None))
        };
        answer.map(|newest| newest.map(|text| Version::parse(text).unwrap()))
    }

    fn apply(&self) -> Result<(), String> {
        self.applied
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn a_newer_release_is_reported_without_downloading_it() {
    let source = FakeSource::answering(vec![Ok(Some("0.6.0"))]);
    let checker = Checker::new(&source, version("0.5.0"));

    assert_eq!(checker.check(), Some(version("0.6.0")));
    assert_eq!(source.applied(), 0);
}

#[test]
fn the_same_or_an_older_release_is_not_an_update() {
    for newest in ["0.5.0", "0.4.0"] {
        let source = FakeSource::answering(vec![Ok(Some(newest))]);
        let checker = Checker::new(&source, version("0.5.0"));

        assert_eq!(checker.check(), None, "{newest}");
    }
}

#[test]
fn no_release_and_a_failing_source_are_no_update() {
    for answer in [Ok(None), Err("network is down".to_owned())] {
        let source = FakeSource::answering(vec![answer]);
        let checker = Checker::new(&source, version("0.5.0"));

        assert_eq!(checker.check(), None);
        assert_eq!(source.applied(), 0);
    }
}

#[test]
fn applying_is_left_to_the_source() {
    let source = FakeSource::default();
    let checker = Checker::new(&source, version("0.5.0"));

    checker.apply().unwrap();

    assert_eq!(source.applied(), 1);
}

#[test]
fn watching_checks_at_once_publishes_a_new_version_once_and_never_applies() {
    let source = FakeSource::answering(vec![
        Err("offline".to_owned()),
        Ok(Some("0.6.0")),
        Ok(Some("0.6.0")),
        Err("offline".to_owned()),
        Ok(Some("0.7.0")),
    ]);
    let checker = Checker::new(&source, version("0.5.0"));
    let (stop_sender, stop) = channel::<()>();
    let published = Cell::new(Vec::new());

    watch(&checker, &stop, Duration::ZERO, |found| {
        let mut seen = published.take();
        seen.push(found);
        let done = seen.len() == 2;
        published.set(seen);
        if done {
            stop_sender.send(()).unwrap();
        }
    });

    assert_eq!(published.take(), [version("0.6.0"), version("0.7.0")]);
    assert_eq!(source.checks(), 5);
    assert_eq!(source.applied(), 0);
}

#[test]
fn watching_ends_when_told_to_stop() {
    let source = FakeSource::default();
    let checker = Checker::new(&source, version("0.5.0"));
    let (stop_sender, stop) = channel::<()>();
    drop(stop_sender);

    watch(&checker, &stop, CHECK_INTERVAL, |_| {
        panic!("nothing to publish")
    });

    assert_eq!(source.checks(), 1);
}

#[test]
fn the_check_runs_every_6_hours_against_this_repository() {
    assert_eq!(CHECK_INTERVAL, Duration::from_secs(6 * 60 * 60));
    assert_eq!(REPOSITORY, "https://github.com/aeternus-oss/dongleless");
}

#[test]
fn the_run_value_starts_the_velopack_stub_not_the_versioned_copy() {
    let root = Path::new("Local").join("Dongleless");
    let installed = root.join("current").join("Dongleless.exe");

    let command = run_command(&installed).unwrap();

    assert_eq!(
        command,
        format!("\"{}\"", root.join("Dongleless.exe").display())
    );
    assert!(!command.contains("current"));
    assert_eq!(RUN_KEY, r"Software\Microsoft\Windows\CurrentVersion\Run");
    assert_eq!(RUN_VALUE, "Dongleless");
}

#[test]
fn a_program_outside_an_install_folder_has_no_run_command() {
    assert_eq!(run_command(Path::new("Dongleless.exe")), None);
}

#[test]
fn velopack_runs_first_in_main() {
    let main =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    let (_, body) = main.split_once("fn main() {\n").expect("a main function");
    let first = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("//"))
        .unwrap();

    assert!(first.contains("VelopackApp::build()"), "{first}");
    let statement = body.split_once(';').unwrap().0;
    assert!(statement.trim_end().ends_with(".run()"), "{statement}");
}

/// Connect's processes as the uninstall hook finds them.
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

    fn running(&mut self) -> std::io::Result<Vec<ConnectProcess>> {
        self.running
            .clone()
            .map_err(|()| std::io::Error::other("cannot list processes"))
    }

    fn close(&mut self) -> std::io::Result<()> {
        self.closes += 1;
        if self.close_fails {
            return Err(std::io::Error::other("Connect is still running"));
        }
        Ok(())
    }

    fn start(&mut self, _debugging_port: u16) -> std::io::Result<()> {
        panic!("the uninstall hook never starts Connect");
    }
}

fn connect(debugging_port: Option<u16>) -> ConnectProcess {
    ConnectProcess {
        pid: 7,
        debugging_port,
    }
}

#[test]
fn uninstalling_closes_connect_left_open_with_its_debugging_port() {
    let mut processes = FakeConnect::with(vec![connect(Some(9222))]);

    assert!(close_unlocked_connect(&mut processes).unwrap());
    assert_eq!(processes.closes, 1);
}

#[test]
fn uninstalling_leaves_connect_alone_when_it_has_no_debugging_port() {
    for running in [vec![], vec![connect(None)]] {
        let mut processes = FakeConnect::with(running);

        assert!(!close_unlocked_connect(&mut processes).unwrap());
        assert_eq!(processes.closes, 0);
    }
}

#[test]
fn uninstalling_reports_a_connect_it_cannot_list_or_close() {
    let mut unlisted = FakeConnect::with(vec![]);
    unlisted.running = Err(());
    assert!(close_unlocked_connect(&mut unlisted).is_err());

    let mut stuck = FakeConnect::with(vec![connect(Some(9222))]);
    stuck.close_fails = true;
    assert!(close_unlocked_connect(&mut stuck).is_err());
}

#[test]
fn an_update_never_applies_at_startup_without_the_users_choice() {
    let main =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    let (_, body) = main.split_once("fn main() {\n").unwrap();
    let statement = body.split_once(';').unwrap().0;

    assert!(
        statement.contains(".set_auto_apply_on_startup(false)"),
        "{statement}"
    );
}
