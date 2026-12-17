use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dongleless::cdp::{CdpDebugger, Debugger, DebuggerError};
use dongleless::connect::{
    ConnectController, ConnectProcess, ConnectProcesses, State, WindowsConnectProcesses,
    DONGLE_IDENTITY, READ_TOY_STATE, REPAIR_BLUETOOTH, SWITCH_TO_BLUETOOTH, UNLOCK_DONGLE_UI,
};
use dongleless::win32::{ProcessInfo, ProcessSystem};
use serde_json::{json, Value};
use tungstenite::Message;

// Verbatim from the driverless spec.
const SPEC_SWITCH_TO_BLUETOOTH: &str =
    r#"hy.toy.connectToyType="bluetooth";hy.toy.setConnectToyMethod("bluetooth")"#;

#[derive(Default)]
struct ProcessTable {
    installed: bool,
    processes: Vec<ConnectProcess>,
    closes: usize,
    started_ports: Vec<u16>,
    refuse_running: bool,
    refuse_close: bool,
    refuse_start: bool,
}

#[derive(Clone)]
struct FakeProcesses(Rc<RefCell<ProcessTable>>);

impl FakeProcesses {
    fn new(running: &[ConnectProcess]) -> Self {
        Self(Rc::new(RefCell::new(ProcessTable {
            installed: true,
            processes: running.to_vec(),
            ..ProcessTable::default()
        })))
    }

    fn not_installed() -> Self {
        let processes = Self::new(&[]);
        processes.0.borrow_mut().installed = false;
        processes
    }

    fn set_running(&self, running: &[ConnectProcess]) {
        self.0.borrow_mut().processes = running.to_vec();
    }

    fn closes(&self) -> usize {
        self.0.borrow().closes
    }

    fn started_ports(&self) -> Vec<u16> {
        self.0.borrow().started_ports.clone()
    }
}

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "access denied")
}

impl ConnectProcesses for FakeProcesses {
    fn is_installed(&mut self) -> bool {
        self.0.borrow().installed
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        let table = self.0.borrow();
        if table.refuse_running {
            return Err(denied());
        }
        Ok(table.processes.clone())
    }

    fn close(&mut self) -> io::Result<()> {
        let mut table = self.0.borrow_mut();
        table.closes += 1;
        if table.refuse_close {
            return Err(denied());
        }
        table.processes.clear();
        Ok(())
    }

    fn start(&mut self, debugging_port: u16) -> io::Result<()> {
        let mut table = self.0.borrow_mut();
        if table.refuse_start {
            return Err(denied());
        }
        table.started_ports.push(debugging_port);
        let pid = 100 + table.started_ports.len() as u32;
        table.processes = vec![attached(pid, debugging_port)];
        Ok(())
    }
}

/// A Connect window holding `hy.toy`, reachable once `answering` is true.
struct Window {
    dongle_connected: Value,
    connect_type: String,
    answering: bool,
    page_names: Vec<String>,
    toy_page: String,
    unlock_answer: bool,
    repaired: bool,
    ports: Vec<u16>,
    evaluated: Vec<(String, String)>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            dongle_connected: Value::Bool(true),
            connect_type: "usb".to_owned(),
            answering: true,
            page_names: vec!["main".to_owned()],
            toy_page: "main".to_owned(),
            unlock_answer: true,
            repaired: false,
            ports: Vec::new(),
            evaluated: Vec::new(),
        }
    }
}

#[derive(Clone, Default)]
struct FakeDebugger(Rc<RefCell<Window>>);

impl FakeDebugger {
    fn with(configure: impl FnOnce(&mut Window)) -> Self {
        let debugger = Self::default();
        configure(&mut debugger.0.borrow_mut());
        debugger
    }

    fn evaluated(&self) -> Vec<(String, String)> {
        self.0.borrow().evaluated.clone()
    }

    fn pages_running(&self, wanted: &str) -> Vec<String> {
        self.evaluated()
            .into_iter()
            .filter(|(_, expression)| expression == wanted)
            .map(|(page, _)| page)
            .collect()
    }

    fn switches(&self) -> Vec<String> {
        self.pages_running(SPEC_SWITCH_TO_BLUETOOTH)
    }

    fn unlocks(&self) -> Vec<String> {
        self.pages_running(UNLOCK_DONGLE_UI)
    }

    fn ports(&self) -> Vec<u16> {
        self.0.borrow().ports.clone()
    }
}

impl Debugger for FakeDebugger {
    fn pages(&mut self, port: u16) -> Result<Vec<String>, DebuggerError> {
        let mut window = self.0.borrow_mut();
        window.ports.push(port);
        if !window.answering {
            return Err(DebuggerError("connection refused".to_owned()));
        }
        Ok(window.page_names.clone())
    }

    fn evaluate(
        &mut self,
        _port: u16,
        page: &str,
        expression: &str,
    ) -> Result<Value, DebuggerError> {
        let mut window = self.0.borrow_mut();
        window
            .evaluated
            .push((page.to_owned(), expression.to_owned()));
        if expression == SPEC_SWITCH_TO_BLUETOOTH {
            window.connect_type = "bluetooth".to_owned();
            return Ok(Value::Null);
        }
        if expression == REPAIR_BLUETOOTH {
            window.repaired = true;
            return Ok(Value::Bool(true));
        }
        if expression == UNLOCK_DONGLE_UI {
            if window.unlock_answer {
                window.dongle_connected = Value::Bool(true);
            }
            return Ok(Value::Bool(window.unlock_answer));
        }
        if page != window.toy_page {
            return Ok(Value::Null);
        }
        Ok(json!([
            window.dongle_connected,
            window.connect_type,
            window.repaired
        ]))
    }
}

#[derive(Clone, Default)]
struct FakeClock(Rc<Cell<f64>>);

impl FakeClock {
    fn set(&self, seconds: f64) {
        self.0.set(seconds);
    }

    fn boxed(&self) -> Box<dyn FnMut() -> Duration> {
        let now = Rc::clone(&self.0);
        Box::new(move || Duration::from_secs_f64(now.get()))
    }
}

fn attached(pid: u32, port: u16) -> ConnectProcess {
    ConnectProcess {
        pid,
        debugging_port: Some(port),
    }
}

fn opened_from_shortcut(pid: u32) -> ConnectProcess {
    ConnectProcess {
        pid,
        debugging_port: None,
    }
}

fn controller(
    processes: &FakeProcesses,
    debugger: &FakeDebugger,
) -> ConnectController<FakeProcesses, FakeDebugger> {
    ConnectController::new(processes.clone(), debugger.clone())
}

fn clocked(
    processes: &FakeProcesses,
    debugger: &FakeDebugger,
    clock: &FakeClock,
) -> ConnectController<FakeProcesses, FakeDebugger> {
    ConnectController::with_clock(processes.clone(), debugger.clone(), clock.boxed())
}

#[test]
fn connect_without_the_debugging_port_is_closed_and_started_with_a_random_free_one() {
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);

    let state = controller(&processes, &FakeDebugger::default()).tick();

    assert_eq!(state, State::Waiting);
    assert_eq!(processes.closes(), 1);
    let ports = processes.started_ports();
    assert_eq!(ports.len(), 1);
    assert!(ports[0] >= 1024);
}

#[test]
fn missing_connect_is_reported_and_nothing_is_started() {
    let processes = FakeProcesses::not_installed();

    assert_eq!(
        controller(&processes, &FakeDebugger::default()).tick(),
        State::NotInstalled
    );
    assert!(processes.started_ports().is_empty());
}

#[test]
fn connect_that_is_not_running_is_not_started() {
    let processes = FakeProcesses::new(&[]);

    assert_eq!(
        controller(&processes, &FakeDebugger::default()).tick(),
        State::Waiting
    );
    assert!(processes.started_ports().is_empty());
}

#[test]
fn unlocked_connect_is_switched_to_bluetooth_over_its_own_port() {
    let debugger = FakeDebugger::default();
    let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

    assert_eq!(controller.tick(), State::Ready);
    assert_eq!(debugger.switches(), ["main"]);
    assert!(debugger.ports().iter().all(|&port| port == 50123));
}

#[test]
fn connect_without_a_dongle_is_unlocked_and_becomes_ready() {
    for dongle_connected in [Value::Bool(false), Value::Null] {
        let debugger = FakeDebugger::with(|window| window.dongle_connected = dongle_connected);
        let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

        assert_eq!(controller.tick(), State::Ready);
        assert_eq!(debugger.unlocks(), ["main"]);
        assert_eq!(debugger.switches(), ["main"]);
    }
}

#[test]
fn the_unlock_runs_before_the_switch_and_the_repair() {
    let debugger = FakeDebugger::default();
    controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger).tick();

    let writes: Vec<String> = debugger
        .evaluated()
        .into_iter()
        .map(|(_, expression)| expression)
        .filter(|expression| expression != READ_TOY_STATE)
        .collect();
    assert_eq!(
        writes,
        [UNLOCK_DONGLE_UI, SWITCH_TO_BLUETOOTH, REPAIR_BLUETOOTH]
    );
}

#[test]
fn the_unlock_runs_once_per_tick() {
    let debugger = FakeDebugger::with(|window| {
        window.page_names = vec!["splash".into(), "main".into(), "other".into()];
    });
    let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

    for expected in 1..=3 {
        assert_eq!(controller.tick(), State::Ready);
        assert_eq!(debugger.unlocks().len(), expected);
    }
}

#[test]
fn a_connect_whose_features_are_missing_waits_then_errors_without_writing() {
    let clock = FakeClock::default();
    let debugger = FakeDebugger::with(|window| {
        window.dongle_connected = Value::Bool(false);
        window.unlock_answer = false;
    });
    let mut controller = clocked(
        &FakeProcesses::new(&[attached(1, 50123)]),
        &debugger,
        &clock,
    );

    assert_eq!(controller.tick(), State::Waiting);
    clock.set(59.0);
    assert_eq!(controller.tick(), State::Waiting);
    clock.set(60.0);
    assert_eq!(controller.tick(), State::Error);
    assert!(debugger.switches().is_empty());
    assert!(debugger.pages_running(REPAIR_BLUETOOTH).is_empty());
}

#[test]
fn the_unlock_expression_is_a_fixed_string() {
    assert!(!UNLOCK_DONGLE_UI.contains("${"));
    assert!(!UNLOCK_DONGLE_UI.contains('`'));
    assert_eq!(DONGLE_IDENTITY, "D:107:AABBCCDDEEFF;");
    assert!(UNLOCK_DONGLE_UI.contains(DONGLE_IDENTITY));
    assert_eq!(SWITCH_TO_BLUETOOTH, SPEC_SWITCH_TO_BLUETOOTH);
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

const EXPRESSIONS: [(&str, &str); 5] = [
    ("READ_TOY_STATE", READ_TOY_STATE),
    ("DONGLE_IDENTITY", DONGLE_IDENTITY),
    ("UNLOCK_DONGLE_UI", UNLOCK_DONGLE_UI),
    ("SWITCH_TO_BLUETOOTH", SWITCH_TO_BLUETOOTH),
    ("REPAIR_BLUETOOTH", REPAIR_BLUETOOTH),
];

/// Fingerprints of the constants of the removed Python `dongleless/connect.py`.
const PYTHON_FINGERPRINTS: [(&str, usize, u64); 5] = [
    ("READ_TOY_STATE", 113, 0x02dc_c85f_3ba0_c3e5),
    ("DONGLE_IDENTITY", 19, 0x3574_c394_d56c_640e),
    ("UNLOCK_DONGLE_UI", 468, 0x6193_6361_3d85_ed12),
    ("SWITCH_TO_BLUETOOTH", 73, 0x3192_3435_ba04_8931),
    ("REPAIR_BLUETOOTH", 840, 0x7ec5_fc7c_0da6_e6ff),
];

#[test]
fn the_fixed_expressions_match_their_python_fingerprints() {
    for ((name, expression), (pinned_name, length, hash)) in
        EXPRESSIONS.iter().zip(PYTHON_FINGERPRINTS)
    {
        assert_eq!(*name, pinned_name);
        assert_eq!(
            (expression.len(), fnv1a(expression)),
            (length, hash),
            "{name}"
        );
    }
}

#[test]
fn connect_already_on_bluetooth_is_left_alone_and_switched_again_if_it_changes() {
    let debugger = FakeDebugger::with(|window| window.connect_type = "bluetooth".into());
    let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

    assert_eq!(controller.tick(), State::Ready);
    assert!(debugger.switches().is_empty());

    debugger.0.borrow_mut().connect_type = "usb".into();

    assert_eq!(controller.tick(), State::Ready);
    assert_eq!(debugger.switches(), ["main"]);
}

#[test]
fn bluetooth_gaps_are_repaired_once_even_if_connect_was_already_on_bluetooth() {
    let debugger = FakeDebugger::with(|window| window.connect_type = "bluetooth".into());
    let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

    controller.tick();
    controller.tick();

    assert_eq!(debugger.pages_running(REPAIR_BLUETOOTH), ["main"]);
}

#[test]
fn only_the_window_holding_the_toy_state_is_switched() {
    let debugger = FakeDebugger::with(|window| {
        window.page_names = vec!["splash".into(), "main".into()];
    });
    let mut controller = controller(&FakeProcesses::new(&[attached(1, 50123)]), &debugger);

    assert_eq!(controller.tick(), State::Ready);
    assert_eq!(debugger.switches(), ["main"]);
}

#[test]
fn an_already_attached_connect_is_preferred_over_a_second_instance() {
    let processes = FakeProcesses::new(&[opened_from_shortcut(2), attached(1, 50123)]);

    assert_eq!(
        controller(&processes, &FakeDebugger::default()).tick(),
        State::Ready
    );
    assert_eq!(processes.closes(), 0);
}

fn silent() -> FakeDebugger {
    FakeDebugger::with(|window| window.answering = false)
}

#[test]
fn a_port_that_never_answers_is_an_error_after_the_startup_time_without_another_restart() {
    let clock = FakeClock::default();
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
    let mut controller = clocked(&processes, &silent(), &clock);

    assert_eq!(controller.tick(), State::Waiting);
    assert_eq!(controller.tick(), State::Waiting);
    clock.set(59.0);
    assert_eq!(controller.tick(), State::Waiting);
    clock.set(60.0);
    assert_eq!(controller.tick(), State::Error);
    assert_eq!(processes.closes(), 1);
    assert_eq!(processes.started_ports().len(), 1);
}

#[test]
fn connect_restarting_itself_without_the_port_is_not_restarted_again() {
    let clock = FakeClock::default();
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
    let mut controller = clocked(&processes, &silent(), &clock);
    controller.tick();

    processes.set_running(&[]);
    assert_eq!(controller.tick(), State::Waiting);
    clock.set(1.0);
    processes.set_running(&[opened_from_shortcut(7)]);

    assert_eq!(controller.tick(), State::Error);
    assert_eq!(processes.closes(), 1);
}

#[test]
fn connect_opened_again_after_being_closed_is_a_new_launch() {
    let clock = FakeClock::default();
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
    let mut controller = clocked(&processes, &silent(), &clock);
    controller.tick();

    processes.set_running(&[]);
    controller.tick();
    clock.set(5.0);
    controller.tick();
    processes.set_running(&[opened_from_shortcut(7)]);

    assert_eq!(controller.tick(), State::Waiting);
    assert_eq!(processes.closes(), 2);
}

#[test]
fn relaunch_after_a_working_session_such_as_an_update_is_restarted_once() {
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
    let mut controller = controller(&processes, &FakeDebugger::default());
    controller.tick();
    assert_eq!(controller.tick(), State::Ready);

    processes.set_running(&[opened_from_shortcut(7)]);

    assert_eq!(controller.tick(), State::Waiting);
    assert_eq!(processes.closes(), 2);
}

#[test]
fn a_window_that_never_exposes_the_toy_state_becomes_an_error() {
    let clock = FakeClock::default();
    let debugger = FakeDebugger::with(|window| window.toy_page = "none".into());
    let mut controller = clocked(
        &FakeProcesses::new(&[attached(1, 50123)]),
        &debugger,
        &clock,
    );

    assert_eq!(controller.tick(), State::Waiting);
    clock.set(60.0);

    assert_eq!(controller.tick(), State::Error);
}

#[test]
fn the_startup_time_starts_over_for_a_new_connect_process() {
    let clock = FakeClock::default();
    let processes = FakeProcesses::new(&[attached(1, 50123)]);
    let mut controller = clocked(&processes, &silent(), &clock);
    controller.tick();

    clock.set(100.0);
    processes.set_running(&[attached(2, 50123)]);

    assert_eq!(controller.tick(), State::Waiting);
}

#[test]
fn a_failing_process_operation_is_reported_as_an_error() {
    let refusals: [fn(&mut ProcessTable); 3] = [
        |table| table.refuse_running = true,
        |table| table.refuse_close = true,
        |table| table.refuse_start = true,
    ];
    for refuse in refusals {
        let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
        refuse(&mut processes.0.borrow_mut());

        assert_eq!(
            controller(&processes, &FakeDebugger::default()).tick(),
            State::Error
        );
    }
}

#[test]
fn a_connect_that_cannot_be_closed_is_not_retried() {
    let processes = FakeProcesses::new(&[opened_from_shortcut(1)]);
    processes.0.borrow_mut().refuse_close = true;
    let mut controller = controller(&processes, &FakeDebugger::default());
    controller.tick();

    assert_eq!(controller.tick(), State::Error);
    assert_eq!(processes.closes(), 1);
}

#[test]
fn close_closes_connect() {
    let processes = FakeProcesses::new(&[attached(1, 50123)]);

    controller(&processes, &FakeDebugger::default()).close();

    assert_eq!(processes.closes(), 1);
}

#[test]
fn close_logs_instead_of_failing_so_quit_can_finish() {
    let processes = FakeProcesses::new(&[attached(1, 50123)]);
    processes.0.borrow_mut().refuse_close = true;

    controller(&processes, &FakeDebugger::default()).close();

    assert_eq!(processes.closes(), 1);
}

struct FakeProcess {
    pid: u32,
    name: String,
    path: String,
    arguments: Vec<String>,
    dies: bool,
    killed: bool,
    denied: bool,
    gone: bool,
    kill_denied: bool,
}

fn process(pid: u32, exe: impl AsRef<Path>, arguments: &[&str]) -> FakeProcess {
    FakeProcess {
        pid,
        name: "Lovense_Connect.exe".to_owned(),
        path: exe.as_ref().to_string_lossy().into_owned(),
        arguments: arguments
            .iter()
            .map(|&argument| argument.to_owned())
            .collect(),
        dies: true,
        killed: false,
        denied: false,
        gone: false,
        kill_denied: false,
    }
}

type Wait = (Vec<u32>, Duration);

/// Stands in for `win32::WindowsProcessApi`.
#[derive(Clone, Default)]
struct FakeSystem {
    processes: Rc<RefCell<BTreeMap<u32, FakeProcess>>>,
    waited: Rc<RefCell<Option<Wait>>>,
}

impl FakeSystem {
    fn new(processes: Vec<FakeProcess>) -> Self {
        let system = Self::default();
        for process in processes {
            system.processes.borrow_mut().insert(process.pid, process);
        }
        system
    }

    fn killed(&self, pid: u32) -> bool {
        self.processes.borrow()[&pid].killed
    }
}

impl ProcessSystem for FakeSystem {
    fn list_processes(&mut self) -> io::Result<Vec<ProcessInfo>> {
        Ok(self
            .processes
            .borrow()
            .values()
            .map(|process| ProcessInfo {
                pid: process.pid,
                name: process.name.clone(),
            })
            .collect())
    }

    fn image_path(&mut self, pid: u32) -> Option<String> {
        let processes = self.processes.borrow();
        let process = processes.get(&pid)?;
        (!process.denied).then(|| process.path.clone())
    }

    fn command_line(&mut self, pid: u32) -> io::Result<Option<Vec<String>>> {
        let processes = self.processes.borrow();
        let Some(process) = processes.get(&pid) else {
            return Ok(None);
        };
        if process.denied || process.gone {
            return Ok(None);
        }
        let mut line = vec![process.path.clone()];
        line.extend(process.arguments.iter().cloned());
        Ok(Some(line))
    }

    fn kill(&mut self, pid: u32) -> io::Result<bool> {
        let mut processes = self.processes.borrow_mut();
        let process = processes.get_mut(&pid).expect("a listed process");
        if process.kill_denied {
            return Err(denied());
        }
        if process.gone {
            return Ok(false);
        }
        process.killed = true;
        Ok(true)
    }

    fn wait_gone(&mut self, pids: &[u32], timeout: Duration) -> Vec<u32> {
        *self.waited.borrow_mut() = Some((pids.to_vec(), timeout));
        let processes = self.processes.borrow();
        pids.iter()
            .copied()
            .filter(|pid| !processes[pid].dies)
            .collect()
    }
}

/// A per-user install under a profile with spaces and non-ASCII characters.
struct Installed {
    _folder: tempfile::TempDir,
    local_app_data: PathBuf,
    exe: PathBuf,
}

fn installed() -> Installed {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let local_app_data = folder
        .path()
        .join("Jos\u{e9} \u{d1}u\u{f1}ez")
        .join("App Data")
        .join("Local");
    let exe = local_app_data
        .join("Lovense")
        .join("Connect")
        .join("Lovense_Connect.exe");
    std::fs::create_dir_all(exe.parent().expect("a parent")).expect("the install folder");
    std::fs::write(&exe, b"").expect("the executable");
    Installed {
        _folder: folder,
        local_app_data,
        exe,
    }
}

fn connect_processes(
    install: &Installed,
    system: &FakeSystem,
) -> WindowsConnectProcesses<FakeSystem> {
    WindowsConnectProcesses::new(Some(&install.local_app_data), system.clone())
}

#[test]
fn connect_is_found_only_at_its_per_user_path() {
    let install = installed();

    assert!(connect_processes(&install, &FakeSystem::default()).is_installed());
    let elsewhere = install.local_app_data.join("elsewhere");
    assert!(!WindowsConnectProcesses::new(Some(&elsewhere), FakeSystem::default()).is_installed());
    assert!(!WindowsConnectProcesses::new(None, FakeSystem::default()).is_installed());
}

#[test]
fn only_the_main_processes_of_the_installed_connect_are_listed_with_their_port() {
    let install = installed();
    let exe = &install.exe;
    let mut other_name = process(5, exe, &[]);
    other_name.name = "explorer.exe".to_owned();
    let system = FakeSystem::new(vec![
        process(1, exe.to_string_lossy().to_uppercase(), &[]),
        process(2, exe, &["--remote-debugging-port=50123"]),
        process(
            3,
            exe,
            &["--type=renderer", "--remote-debugging-port=50123"],
        ),
        process(4, "C:/Other/Lovense_Connect.exe", &[]),
        other_name,
    ]);

    let running = connect_processes(&install, &system)
        .running()
        .expect("a listing");

    assert_eq!(running, [opened_from_shortcut(1), attached(2, 50123)]);
}

#[test]
fn a_process_that_exits_while_being_listed_is_skipped() {
    let install = installed();
    let mut gone = process(1, &install.exe, &[]);
    gone.gone = true;

    let running = connect_processes(&install, &FakeSystem::new(vec![gone]))
        .running()
        .expect("a listing");

    assert!(running.is_empty());
}

#[test]
fn only_the_main_process_reports_the_debugging_port() {
    let install = installed();
    let exe = &install.exe;
    let system = FakeSystem::new(vec![
        process(10, exe, &["--remote-debugging-port=9333"]),
        process(
            11,
            exe,
            &["--type=gpu-process", "--remote-debugging-port=9333"],
        ),
        process(12, exe, &["--type=utility"]),
    ]);

    let running = connect_processes(&install, &system)
        .running()
        .expect("a listing");

    assert_eq!(running, [attached(10, 9333)]);
}

#[test]
fn processes_whose_path_or_command_line_is_denied_are_skipped() {
    let install = installed();
    let exe = &install.exe;
    let mut hidden_path = process(1, exe, &[]);
    hidden_path.denied = true;
    let mut hidden_arguments = process(2, exe, &["--remote-debugging-port=1"]);
    hidden_arguments.gone = true;
    let visible = process(3, exe, &["--remote-debugging-port=50123"]);
    let system = FakeSystem::new(vec![hidden_path, hidden_arguments, visible]);

    let running = connect_processes(&install, &system)
        .running()
        .expect("a listing");

    assert_eq!(running, [attached(3, 50123)]);
}

#[test]
fn closing_skips_processes_that_already_exited_and_waits_for_the_rest() {
    let install = installed();
    let mut gone = process(1, &install.exe, &[]);
    gone.gone = true;
    let system = FakeSystem::new(vec![gone, process(2, &install.exe, &[])]);

    connect_processes(&install, &system)
        .close()
        .expect("a closed Connect");

    assert!(system.killed(2));
    let waited = system.waited.borrow().clone().expect("a wait");
    assert_eq!(waited.0, [2]);
}

#[test]
fn closing_kills_every_connect_process_including_its_helpers() {
    let install = installed();
    let mut other = process(3, &install.exe, &[]);
    other.name = "explorer.exe".to_owned();
    let system = FakeSystem::new(vec![
        process(1, &install.exe, &[]),
        process(2, &install.exe, &["--type=gpu-process"]),
        other,
    ]);

    connect_processes(&install, &system)
        .close()
        .expect("a closed Connect");

    assert_eq!(
        (system.killed(1), system.killed(2), system.killed(3)),
        (true, true, false)
    );
}

#[test]
fn a_connect_that_will_not_close_is_an_error() {
    for kill_denied in [false, true] {
        let install = installed();
        let mut stubborn = process(1, &install.exe, &[]);
        stubborn.dies = false;
        stubborn.kill_denied = kill_denied;
        let system = FakeSystem::new(vec![stubborn]);

        assert!(connect_processes(&install, &system).close().is_err());
    }
}

type Launch = (PathBuf, Vec<String>, PathBuf);

#[test]
fn connect_is_started_with_the_port_as_a_separate_argument() {
    let install = installed();
    let calls: Rc<RefCell<Vec<Launch>>> = Rc::default();
    let recorded = Rc::clone(&calls);
    let mut processes = WindowsConnectProcesses::with_launcher(
        Some(&install.local_app_data),
        FakeSystem::default(),
        Box::new(move |exe, arguments, directory| {
            recorded.borrow_mut().push((
                exe.to_path_buf(),
                arguments.to_vec(),
                directory.to_path_buf(),
            ));
            Ok(())
        }),
    );

    processes.start(50123).expect("a started Connect");

    let calls = calls.borrow();
    let (exe, arguments, directory) = &calls[0];
    assert_eq!(exe, &install.exe);
    assert_eq!(arguments, &["--remote-debugging-port=50123"]);
    assert_eq!(Some(directory.as_path()), install.exe.parent());
}

type Requests = Arc<Mutex<Vec<(String, Value)>>>;

/// Speaks just enough of Chromium's debugging protocol, on a free local port.
fn fake_devtools(result: Value) -> (Requests, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("an address").port();
    let requests: Requests = Arc::default();
    let recorded = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            serve(stream, &result, &recorded);
        }
    });
    (requests, port)
}

fn serve(mut stream: TcpStream, result: &Value, requests: &Requests) {
    let mut start = [0u8; 64];
    let peeked = stream.peek(&mut start).unwrap_or(0);
    if start[..peeked].starts_with(b"GET /json/list ") {
        list_targets(&mut stream);
        return;
    }
    let path = Arc::new(Mutex::new(String::new()));
    let seen = Arc::clone(&path);
    let accepted = tungstenite::accept_hdr(
        stream,
        move |request: &tungstenite::handshake::server::Request, response| {
            *seen.lock().expect("the path") = request.uri().path().to_owned();
            Ok(response)
        },
    );
    let Ok(mut socket) = accepted else { return };
    let Ok(Message::Text(text)) = socket.read() else {
        return;
    };
    let request: Value = serde_json::from_str(text.as_str()).expect("a JSON request");
    let path = path.lock().expect("the path").clone();
    requests.lock().expect("the requests").push((path, request));
    let event = json!({"method": "Some.event"});
    let reply = json!({"id": 1, "result": result});
    let _ = socket.send(Message::text(event.to_string()));
    let _ = socket.send(Message::text(reply.to_string()));
}

fn list_targets(stream: &mut TcpStream) {
    use std::io::Write;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
        head.push(byte[0]);
    }
    let url = "ws://localhost:1/devtools/page/";
    let body = json!([
        {"type": "service_worker", "webSocketDebuggerUrl": format!("{url}worker")},
        {"type": "page", "webSocketDebuggerUrl": format!("{url}main")},
    ])
    .to_string();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

#[test]
fn an_expression_is_evaluated_in_a_window_over_the_debugging_port() {
    for value in [json!([true, "usb"]), json!([true, "x".repeat(200)])] {
        let (requests, port) = fake_devtools(json!({"result": {"type": "object", "value": value}}));
        let mut debugger = CdpDebugger;

        let pages = debugger.pages(port).expect("the windows");
        let result = debugger
            .evaluate(port, &pages[0], SWITCH_TO_BLUETOOTH)
            .expect("a value");

        assert_eq!(pages.len(), 1);
        assert_eq!(result, value);
        let requests = requests.lock().expect("the requests");
        let (path, request) = &requests[0];
        assert_eq!(path, "/devtools/page/main");
        assert_eq!(request["method"], "Runtime.evaluate");
        assert_eq!(
            request["params"],
            json!({"expression": SWITCH_TO_BLUETOOTH, "returnByValue": true})
        );
    }
}

#[test]
fn an_expression_the_page_rejects_is_a_debugger_error() {
    let (_, port) = fake_devtools(json!({
        "result": {"type": "object"},
        "exceptionDetails": {"text": "Uncaught"},
    }));

    assert!(CdpDebugger
        .evaluate(port, "/devtools/page/main", "boom")
        .is_err());
}

#[test]
fn a_port_nobody_listens_on_is_a_debugger_error() {
    let port = {
        let closed = TcpListener::bind("127.0.0.1:0").expect("a free port");
        closed.local_addr().expect("an address").port()
    };

    assert!(CdpDebugger.pages(port).is_err());
    assert!(CdpDebugger
        .evaluate(port, "/devtools/page/main", "1")
        .is_err());
}
