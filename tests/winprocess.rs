use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use dongleless::win32::{
    CommandLineQuery, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, Handle,
    Kernel, ProcessInfo, ProcessSystem, WAIT_OBJECT_0, WAIT_TIMEOUT, WatchedProcess,
    WindowsProcessApi, canonical_path, without_verbatim_prefix,
};

enum Opened {
    Snapshot(Vec<(u32, String)>),
    Process(u32),
}

type CommandLineReader = Box<dyn FnMut(usize) -> CommandLineQuery>;

/// A process table: pid -> name, plus per-pid failures, with handle bookkeeping.
#[derive(Default)]
struct FakeKernel {
    processes: Vec<(u32, String)>,
    denied: BTreeSet<u32>,
    stubborn: BTreeSet<u32>,
    exiting: BTreeSet<u32>,
    error: u32,
    open_handles: BTreeMap<Handle, Opened>,
    next_handle: Handle,
    cursor: usize,
    terminated: Vec<u32>,
    command_line: Option<CommandLineReader>,
    split: Vec<String>,
}

impl FakeKernel {
    fn new(processes: &[(u32, &str)]) -> Self {
        Self {
            processes: processes
                .iter()
                .map(|&(pid, name)| (pid, name.to_owned()))
                .collect(),
            next_handle: 100,
            ..Self::default()
        }
    }

    fn with(mut self, configure: impl FnOnce(&mut Self)) -> Self {
        configure(&mut self);
        self
    }

    fn handle(&mut self, opened: Opened) -> Handle {
        self.next_handle += 1;
        self.open_handles.insert(self.next_handle, opened);
        self.next_handle
    }

    fn pid(&self, handle: Handle) -> u32 {
        match self.open_handles.get(&handle) {
            Some(Opened::Process(pid)) => *pid,
            _ => panic!("handle {handle} is not an open process"),
        }
    }

    fn fill(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
        let Some(Opened::Snapshot(table)) = self.open_handles.get(&snapshot) else {
            panic!("handle {snapshot} is not an open snapshot");
        };
        let Some((pid, name)) = table.get(self.cursor).cloned() else {
            self.error = ERROR_NO_MORE_FILES;
            return None;
        };
        Some(ProcessInfo { pid, name })
    }
}

impl Kernel for FakeKernel {
    fn last_error(&self) -> u32 {
        self.error
    }

    fn snapshot_processes(&mut self) -> Option<Handle> {
        let table = self.processes.clone();
        Some(self.handle(Opened::Snapshot(table)))
    }

    fn first_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
        self.cursor = 0;
        self.fill(snapshot)
    }

    fn next_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
        self.cursor += 1;
        self.fill(snapshot)
    }

    fn open_process(&mut self, _access: u32, pid: u32) -> Option<Handle> {
        if !self.processes.iter().any(|(known, _)| *known == pid) {
            self.error = ERROR_INVALID_PARAMETER;
            return None;
        }
        if self.denied.contains(&pid) {
            self.error = ERROR_ACCESS_DENIED;
            return None;
        }
        Some(self.handle(Opened::Process(pid)))
    }

    fn close_handle(&mut self, handle: Handle) {
        assert!(self.open_handles.remove(&handle).is_some(), "closed twice");
    }

    fn image_name(&mut self, process: Handle) -> Option<String> {
        let pid = self.pid(process);
        let name = &self.processes.iter().find(|(known, _)| *known == pid)?.1;
        Some(format!("C:\\Apps\\{name}"))
    }

    fn terminate(&mut self, process: Handle) -> bool {
        let pid = self.pid(process);
        if self.stubborn.contains(&pid) || self.exiting.contains(&pid) {
            self.error = ERROR_ACCESS_DENIED;
            return false;
        }
        self.terminated.push(pid);
        true
    }

    fn wait(&mut self, handle: Handle, _milliseconds: u32) -> u32 {
        if self.stubborn.contains(&self.pid(handle)) {
            WAIT_TIMEOUT
        } else {
            WAIT_OBJECT_0
        }
    }

    fn query_command_line(&mut self, process: Handle, buffer_bytes: usize) -> CommandLineQuery {
        self.pid(process);
        match &mut self.command_line {
            Some(read) => read(buffer_bytes),
            None => CommandLineQuery::Failed,
        }
    }

    fn split_command_line(&mut self, text: &str) -> Option<Vec<String>> {
        self.split.push(text.to_owned());
        Some(vec![
            "C:\\Apps\\Lovense_Connect.exe".to_owned(),
            "--remote-debugging-port=9333".to_owned(),
        ])
    }
}

fn pids(pids: &[u32]) -> BTreeSet<u32> {
    pids.iter().copied().collect()
}

#[test]
fn processes_are_listed_with_their_image_names_and_the_snapshot_is_closed() {
    let mut system = WindowsProcessApi::new(FakeKernel::new(&[
        (4, "System"),
        (1200, "Lovense_Connect.exe"),
    ]));

    let listed = system.list_processes().expect("a listing");

    assert_eq!(
        listed,
        [
            ProcessInfo {
                pid: 4,
                name: "System".to_owned()
            },
            ProcessInfo {
                pid: 1200,
                name: "Lovense_Connect.exe".to_owned()
            },
        ]
    );
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn image_path_is_none_when_access_is_denied_or_the_process_is_gone() {
    let kernel =
        FakeKernel::new(&[(1, "a.exe"), (2, "b.exe")]).with(|kernel| kernel.denied = pids(&[2]));
    let mut system = WindowsProcessApi::new(kernel);

    assert_eq!(system.image_path(1).as_deref(), Some("C:\\Apps\\a.exe"));
    assert_eq!(system.image_path(2), None);
    assert_eq!(system.image_path(3), None);
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn command_line_is_none_when_access_is_denied_or_the_query_fails() {
    let kernel =
        FakeKernel::new(&[(1, "a.exe"), (2, "b.exe")]).with(|kernel| kernel.denied = pids(&[2]));
    let mut system = WindowsProcessApi::new(kernel);

    assert_eq!(system.command_line(2).expect("no failure"), None);
    assert_eq!(system.command_line(1).expect("no failure"), None);
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn kill_reports_whether_it_terminated_a_live_process() {
    let kernel =
        FakeKernel::new(&[(1, "a.exe"), (2, "b.exe")]).with(|kernel| kernel.exiting = pids(&[2]));
    let mut system = WindowsProcessApi::new(kernel);

    assert!(system.kill(1).expect("a kill"));
    assert!(!system.kill(2).expect("an exiting process"));
    assert!(!system.kill(3).expect("a gone process"));
    assert_eq!(system.kernel().terminated, [1]);
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn kill_fails_when_the_process_cannot_be_terminated() {
    let failures: [fn(&mut FakeKernel); 2] = [
        |kernel| kernel.denied = pids(&[1]),
        |kernel| kernel.stubborn = pids(&[1]),
    ];
    for failure in failures {
        let mut system = WindowsProcessApi::new(FakeKernel::new(&[(1, "a.exe")]).with(failure));

        assert!(system.kill(1).is_err());
        assert!(system.kernel().open_handles.is_empty());
    }
}

#[test]
fn wait_gone_returns_only_the_processes_still_alive() {
    let kernel = FakeKernel::new(&[(1, "a.exe"), (2, "b.exe"), (3, "c.exe")]).with(|kernel| {
        kernel.stubborn = pids(&[2]);
        kernel.denied = pids(&[3]);
    });
    let mut system = WindowsProcessApi::new(kernel);

    assert_eq!(
        system.wait_gone(&[1, 2, 3, 4], Duration::from_millis(100)),
        [2, 3]
    );
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn command_line_is_read_after_growing_the_buffer_and_split_into_arguments() {
    let text = r#""C:\Apps\Lovense_Connect.exe" --remote-debugging-port=9333"#;
    let sizes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = std::rc::Rc::clone(&sizes);
    let kernel = FakeKernel::new(&[(1, "Lovense_Connect.exe")]).with(|kernel| {
        kernel.command_line = Some(Box::new(move |size| {
            seen.borrow_mut().push(size);
            if size < 4096 {
                CommandLineQuery::TooSmall { needed: 4096 }
            } else {
                CommandLineQuery::Text(text.to_owned())
            }
        }));
    });
    let mut system = WindowsProcessApi::new(kernel);

    let arguments = system.command_line(1).expect("no failure");

    assert_eq!(
        arguments.as_deref(),
        Some(
            &[
                "C:\\Apps\\Lovense_Connect.exe".to_owned(),
                "--remote-debugging-port=9333".to_owned(),
            ][..]
        )
    );
    assert_eq!(*sizes.borrow(), [1024, 4096]);
    assert_eq!(system.kernel().split, [text]);
    assert!(system.kernel().open_handles.is_empty());
}

#[test]
fn an_empty_command_line_has_no_arguments_and_is_never_split() {
    let kernel = FakeKernel::new(&[(1, "a.exe")]).with(|kernel| {
        kernel.command_line = Some(Box::new(|_| CommandLineQuery::Text("  ".to_owned())));
    });
    let mut system = WindowsProcessApi::new(kernel);

    assert_eq!(
        system.command_line(1).expect("no failure"),
        Some(Vec::new())
    );
    assert!(system.kernel().split.is_empty());
}

#[test]
fn unsafe_code_lives_only_in_the_win32_module() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&sources).expect("the source folder") {
        let path = entry.expect("a source file").path();
        if !path.is_file() || path.file_name().is_some_and(|name| name == "win32.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a readable source");
        assert!(
            !source.contains("unsafe {") && !source.contains("unsafe fn"),
            "{} uses unsafe",
            path.display()
        );
    }
}

#[test]
fn a_watched_process_is_running_until_it_exits_and_its_handle_is_closed_once() {
    let mut kernel =
        FakeKernel::new(&[(7, "Lovense_Connect.exe")]).with(|kernel| kernel.stubborn = pids(&[7]));
    {
        let mut watch = WatchedProcess::open_with(&mut kernel, 7).expect("an open process");
        assert!(watch.is_running());
        assert!(watch.is_running());
        watch.kernel_mut().stubborn.clear();
        assert!(!watch.is_running());
    }
    assert!(kernel.open_handles.is_empty());
}

#[test]
fn watching_a_gone_or_protected_process_fails_with_a_matching_kind() {
    let mut kernel = FakeKernel::new(&[(2, "b.exe")]).with(|kernel| kernel.denied = pids(&[2]));

    let gone = WatchedProcess::open_with(&mut kernel, 3)
        .err()
        .expect("an error");
    assert_eq!(gone.kind(), std::io::ErrorKind::NotFound);
    let denied = WatchedProcess::open_with(&mut kernel, 2)
        .err()
        .expect("an error");
    assert_eq!(denied.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(kernel.open_handles.is_empty());
}

#[test]
fn canonical_paths_drop_the_verbatim_prefix() {
    assert_eq!(
        without_verbatim_prefix(PathBuf::from(r"\\?\C:\Users\A\Lovense")),
        PathBuf::from(r"C:\Users\A\Lovense")
    );
    assert_eq!(
        without_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\Connect")),
        PathBuf::from(r"\\server\share\Connect")
    );
    assert_eq!(
        without_verbatim_prefix(PathBuf::from(r"C:\Plain")),
        PathBuf::from(r"C:\Plain")
    );
}

#[test]
fn canonical_path_resolves_parent_steps_and_fails_for_a_missing_path() {
    let root = tempfile::TempDir::new().unwrap();
    let inner = root.path().join("Connect");
    std::fs::create_dir(&inner).unwrap();

    let canonical = canonical_path(&inner.join("..").join("Connect")).expect("a canonical path");

    assert_eq!(canonical, canonical_path(&inner).unwrap());
    assert!(!canonical.to_string_lossy().starts_with(r"\\?\"));
    assert!(canonical_path(&root.path().join("missing")).is_err());
}
