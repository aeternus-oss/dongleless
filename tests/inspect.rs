use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use dongleless::cdp::{Debugger, DebuggerError};
use dongleless::connect::{ConnectProcess, ConnectProcesses};
use dongleless::inspect;
use serde_json::{Value, json};
use tempfile::TempDir;

fn install_connect(local_app_data: &Path, executable: &[u8]) -> PathBuf {
    let folder = local_app_data.join("Lovense").join("Connect");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Lovense_Connect.exe"), executable).unwrap();
    folder
}

const FUSE_SENTINEL: &[u8] = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX";

#[derive(Default)]
struct FakeProcesses {
    running: Vec<ConnectProcess>,
    refuse_listing: bool,
    closes_or_starts: usize,
}

impl FakeProcesses {
    fn with_port(port: Option<u16>) -> Self {
        Self {
            running: vec![ConnectProcess {
                pid: 7,
                debugging_port: port,
            }],
            ..Self::default()
        }
    }
}

impl ConnectProcesses for FakeProcesses {
    fn is_installed(&mut self) -> bool {
        true
    }

    fn running(&mut self) -> io::Result<Vec<ConnectProcess>> {
        if self.refuse_listing {
            return Err(io::Error::other("denied"));
        }
        Ok(self.running.clone())
    }

    fn close(&mut self) -> io::Result<()> {
        self.closes_or_starts += 1;
        Ok(())
    }

    fn start(&mut self, _debugging_port: u16) -> io::Result<()> {
        self.closes_or_starts += 1;
        Ok(())
    }
}

#[derive(Default)]
struct FakeDebugger {
    answers: BTreeMap<String, Result<Value, DebuggerError>>,
    refuse_pages: bool,
    evaluated: Vec<String>,
}

impl FakeDebugger {
    fn answering(page: &str, answer: Result<Value, DebuggerError>) -> Self {
        Self {
            answers: BTreeMap::from([(page.to_string(), answer)]),
            ..Self::default()
        }
    }
}

impl Debugger for FakeDebugger {
    fn pages(&mut self, _port: u16) -> Result<Vec<String>, DebuggerError> {
        if self.refuse_pages {
            return Err(DebuggerError("refused".into()));
        }
        Ok(self.answers.keys().cloned().collect())
    }

    fn evaluate(
        &mut self,
        _port: u16,
        page: &str,
        expression: &str,
    ) -> Result<Value, DebuggerError> {
        self.evaluated.push(expression.to_string());
        self.answers[page].clone()
    }
}

fn write_resource(folder: &Path, relative: &str, content: &[u8]) {
    let path = folder.join("resources").join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn version_resource(major: u32, minor: u32, build: u32, revision: u32) -> Vec<u8> {
    let words = [
        0xFEEF_04BD,
        0x0001_0000,
        (major << 16) | minor,
        (build << 16) | revision,
        0,
        0,
    ];
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

fn asar(header: &Value) -> Vec<u8> {
    let text = header.to_string().into_bytes();
    let padded_length = text.len().next_multiple_of(4);
    let sizes = [4, padded_length + 8, padded_length + 4, text.len()];
    let mut archive: Vec<u8> = sizes
        .iter()
        .flat_map(|&size| u32::try_from(size).unwrap().to_le_bytes())
        .collect();
    archive.extend(&text);
    archive.resize(16 + padded_length, 0);
    archive
}

fn run_binary(local_app_data: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_Dongleless"));
    command.arg("inspect-connect").env_remove("LOCALAPPDATA");
    if let Some(root) = local_app_data {
        command.env("LOCALAPPDATA", root);
    }
    command.output().expect("the binary starts")
}

fn parsed_report(folder: &Path) -> Value {
    serde_json::from_str(&inspect::report(folder)).expect("the report is JSON")
}

#[test]
fn an_electron_older_than_fuses_is_still_reported_as_electron() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ no sentinel");
    fs::write(folder.join("LICENSE.electron.txt"), b"").unwrap();

    assert_eq!(parsed_report(&folder)["electron"], "Electron without fuses");
}

#[test]
fn not_electron_without_the_fuse_sentinel() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ plain nw.exe");

    let report = parsed_report(&folder);

    assert_eq!(report["electron"], "not Electron");
    assert_eq!(report["version"], Value::Null);
    assert_eq!(report["installed"], true);
}

#[test]
fn electron_with_fuses_reports_version_fuses_and_serial_hints() {
    let root = TempDir::new().unwrap();
    let mut executable = b"MZ".to_vec();
    executable.extend(version_resource(1, 2, 3, 4));
    executable.extend(b"pad");
    executable.extend(FUSE_SENTINEL);
    executable.extend([1, 3]);
    executable.extend(b"01rtail");
    let folder = install_connect(root.path(), &executable);
    let addon =
        "app.asar.unpacked/node_modules/@serialport/bindings-cpp/build/Release/bindings.node";
    for relative in ["app.asar", addon, "locales/en.json"] {
        write_resource(&folder, relative, b"");
    }

    let report = parsed_report(&folder);

    assert_eq!(report["install_path"], folder.to_str().unwrap());
    assert_eq!(report["version"], "1.2.3.4");
    assert_eq!(
        report["electron"],
        json!({
            "fuse_version": 1,
            "fuse_wire": "01r",
            "fuses": {
                "RunAsNode": "disabled",
                "EnableCookieEncryption": "enabled",
                "EnableNodeOptionsEnvironmentVariable": "removed",
            },
        })
    );
    assert_eq!(report["serial_hints"], json!([addon]));
}

fn pad_to(executable: &mut Vec<u8>, offset: usize) {
    executable.resize(offset, b'x');
}

#[test]
fn signatures_split_across_read_chunks_are_still_found() {
    let root = TempDir::new().unwrap();
    let mut executable = b"MZ".to_vec();
    executable.extend(&FUSE_SENTINEL[..10]);
    pad_to(&mut executable, 64 * 1024 - 2);
    executable.extend(version_resource(5, 6, 7, 8));
    pad_to(&mut executable, 128 * 1024 - FUSE_SENTINEL.len() - 2 - 4);
    executable.extend(FUSE_SENTINEL);
    executable.extend([1, 8]);
    executable.extend(b"10r01r01");
    pad_to(&mut executable, 192 * 1024 - 1);
    executable.extend(version_resource(9, 9, 9, 9));
    executable.extend(FUSE_SENTINEL);
    executable.extend([2, 1, b'1']);
    let folder = install_connect(root.path(), &executable);

    let report = parsed_report(&folder);

    assert_eq!(report["version"], "5.6.7.8");
    assert_eq!(report["electron"]["fuse_version"], 1);
    assert_eq!(report["electron"]["fuse_wire"], "10r01r01");
}

#[test]
fn a_fuse_wire_cut_by_the_end_of_the_file_keeps_what_is_there() {
    let root = TempDir::new().unwrap();
    let mut executable = b"MZ".to_vec();
    executable.extend(FUSE_SENTINEL);
    executable.extend([1, 8]);
    executable.extend(b"10");
    let folder = install_connect(root.path(), &executable);

    let report = parsed_report(&folder);

    assert_eq!(report["electron"]["fuse_wire"], "10");
}

#[test]
fn serial_hints_include_files_inside_app_asar() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ");
    let header = json!({"files": {
        "node_modules": {"files": {"serialport": {"files": {
            "package.json": {"size": 2, "offset": "0"},
        }}}},
        "index.js": {"size": 1, "offset": "2"},
    }});
    write_resource(&folder, "app.asar", &asar(&header));

    assert_eq!(
        parsed_report(&folder)["serial_hints"],
        json!(["app.asar/node_modules/serialport/package.json"])
    );
}

#[test]
fn a_folder_without_connect_is_reported_as_not_installed() {
    let root = TempDir::new().unwrap();

    let report = parsed_report(&root.path().join("missing"));

    assert_eq!(report["installed"], false);
    assert_eq!(report["cdp"], "unavailable");
    assert_eq!(
        report["cdp_hint"],
        "Connect is not installed for this user."
    );
}

#[test]
fn pages_are_read_with_a_read_only_expression_without_touching_connect() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ");
    let answer = json!({"require": "function"});
    let mut processes = FakeProcesses::with_port(Some(9333));
    let mut debugger = FakeDebugger::answering("/devtools/page/A", Ok(answer.clone()));

    let report = inspect::inspect_connect(&folder, &mut processes, &mut debugger);

    assert_eq!(
        report["cdp"],
        json!({"port": 9333, "pages": [{"page": "/devtools/page/A", "result": answer}]})
    );
    assert_eq!(debugger.evaluated, [inspect::INSPECT_EXPRESSION]);
    assert_eq!(processes.closes_or_starts, 0);
    for writer in [
        "setConnectToyMethod",
        "connectToyType=",
        "searchToys",
        "dispatch",
        "connectToy(",
        "delete ",
    ] {
        assert!(!inspect::INSPECT_EXPRESSION.contains(writer), "{writer}");
    }
}

#[test]
fn without_a_debugging_port_cdp_is_unavailable_with_a_hint() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ");

    let report = inspect::inspect_connect(
        &folder,
        &mut FakeProcesses::with_port(None),
        &mut FakeDebugger::default(),
    );

    assert_eq!(report["cdp"], "unavailable");
    assert_eq!(
        report["cdp_hint"],
        "Connect has no debugging port. Start Dongleless, which restarts Connect once with one, \
         then run inspect-connect again."
    );
}

#[test]
fn page_and_listing_errors_are_recorded() {
    let root = TempDir::new().unwrap();
    let folder = install_connect(root.path(), b"MZ");
    let mut running = FakeProcesses::with_port(Some(9333));

    let mut failing_page = FakeDebugger::answering("/p", Err(DebuggerError("boom".into())));
    let page_report = inspect::inspect_connect(&folder, &mut running, &mut failing_page);
    let mut failing_list = FakeDebugger {
        refuse_pages: true,
        ..FakeDebugger::default()
    };
    let list_report = inspect::inspect_connect(&folder, &mut running, &mut failing_list);
    running.refuse_listing = true;
    let process_report = inspect::inspect_connect(&folder, &mut running, &mut failing_list);

    assert_eq!(
        page_report["cdp"]["pages"],
        json!([{"page": "/p", "error": "boom"}])
    );
    assert_eq!(
        list_report["cdp"],
        json!({"port": 9333, "error": "refused"})
    );
    assert_eq!(
        process_report["cdp_hint"],
        "Cannot list Connect's processes: denied"
    );
}

#[test]
fn inspect_connect_prints_the_report_and_writes_it_to_local_app_data() {
    let root = TempDir::new().unwrap();
    install_connect(root.path(), b"MZ");

    let output = run_binary(Some(root.path()));

    assert!(output.status.success());
    let printed: Value = serde_json::from_slice(&output.stdout).expect("stdout is the report");
    let path = root
        .path()
        .join("Dongleless")
        .join("connect-inspection.json");
    let written: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(printed["installed"], true);
    assert_eq!(written, printed);
}

#[test]
fn a_missing_connect_folder_is_reported_and_fails_with_a_clear_message() {
    let root = TempDir::new().unwrap();

    let output = run_binary(Some(root.path()));

    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("Lovense Connect is not installed"),
        "{message}"
    );
    assert!(message.contains("Connect"), "{message}");
    let printed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(printed["installed"], false);
    let written = root
        .path()
        .join("Dongleless")
        .join("connect-inspection.json");
    assert!(written.is_file());
}

#[test]
fn inspect_connect_fails_without_local_app_data() {
    let output = run_binary(None);

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("LOCALAPPDATA is not set"));
}
