//! Find, inspect, watch, kill, wait for and launch Windows processes.
//!
//! The process logic runs on a [`Kernel`], so tests drive it with a fake. The real
//! kernel lives behind `cfg(windows)` and is the only `unsafe` code in the crate.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_NO_MORE_FILES: u32 = 18;
pub const ERROR_INVALID_PARAMETER: u32 = 87;
pub const WAIT_OBJECT_0: u32 = 0x0000_0000;
pub const WAIT_TIMEOUT: u32 = 0x0000_0102;
pub const PROCESS_TERMINATE: u32 = 0x0001;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const SYNCHRONIZE: u32 = 0x0010_0000;
pub const COMMAND_LINE_START_BYTES: usize = 1024;
pub const COMMAND_LINE_LIMIT_BYTES: usize = 1 << 20;

#[cfg(windows)]
pub mod shell;

/// An opaque kernel handle value.
pub type Handle = isize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
}

/// The outcome of one attempt to read a process's command line into a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandLineQuery {
    Text(String),
    TooSmall { needed: usize },
    Failed,
}

/// The raw kernel calls, one method per call, with failures reported through `last_error`.
pub trait Kernel {
    fn last_error(&self) -> u32;
    fn snapshot_processes(&mut self) -> Option<Handle>;
    fn first_process(&mut self, snapshot: Handle) -> Option<ProcessInfo>;
    fn next_process(&mut self, snapshot: Handle) -> Option<ProcessInfo>;
    fn open_process(&mut self, access: u32, pid: u32) -> Option<Handle>;
    fn close_handle(&mut self, handle: Handle);
    fn image_name(&mut self, process: Handle) -> Option<String>;
    fn terminate(&mut self, process: Handle) -> bool;
    fn wait(&mut self, handle: Handle, milliseconds: u32) -> u32;
    fn query_command_line(&mut self, process: Handle, buffer_bytes: usize) -> CommandLineQuery;
    fn split_command_line(&mut self, text: &str) -> Option<Vec<String>>;
}

/// The few process operations Dongleless needs.
pub trait ProcessSystem {
    fn list_processes(&mut self) -> io::Result<Vec<ProcessInfo>>;
    /// The full path of the process's executable, or `None` when access is denied or it is gone.
    fn image_path(&mut self, pid: u32) -> Option<String>;
    /// The process's arguments, or `None` when access is denied or it is gone.
    fn command_line(&mut self, pid: u32) -> io::Result<Option<Vec<String>>>;
    /// `true` when the process was terminated, `false` when it was already gone.
    fn kill(&mut self, pid: u32) -> io::Result<bool>;
    /// Waits up to `timeout` in total and returns the pids still alive.
    fn wait_gone(&mut self, pids: &[u32], timeout: Duration) -> Vec<u32>;
}

impl<K: Kernel + ?Sized> Kernel for &mut K {
    fn last_error(&self) -> u32 {
        (**self).last_error()
    }
    fn snapshot_processes(&mut self) -> Option<Handle> {
        (**self).snapshot_processes()
    }
    fn first_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
        (**self).first_process(snapshot)
    }
    fn next_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
        (**self).next_process(snapshot)
    }
    fn open_process(&mut self, access: u32, pid: u32) -> Option<Handle> {
        (**self).open_process(access, pid)
    }
    fn close_handle(&mut self, handle: Handle) {
        (**self).close_handle(handle);
    }
    fn image_name(&mut self, process: Handle) -> Option<String> {
        (**self).image_name(process)
    }
    fn terminate(&mut self, process: Handle) -> bool {
        (**self).terminate(process)
    }
    fn wait(&mut self, handle: Handle, milliseconds: u32) -> u32 {
        (**self).wait(handle, milliseconds)
    }
    fn query_command_line(&mut self, process: Handle, buffer_bytes: usize) -> CommandLineQuery {
        (**self).query_command_line(process, buffer_bytes)
    }
    fn split_command_line(&mut self, text: &str) -> Option<Vec<String>> {
        (**self).split_command_line(text)
    }
}

/// A held handle to one process, so that checking whether it still runs needs no snapshot.
pub struct WatchedProcess<K: Kernel> {
    kernel: K,
    handle: Handle,
}

impl<K: Kernel> WatchedProcess<K> {
    /// Opens `pid` for waiting. A gone process gives `NotFound`, a protected one
    /// `PermissionDenied`.
    pub fn open_with(mut kernel: K, pid: u32) -> io::Result<Self> {
        match kernel.open_process(SYNCHRONIZE, pid) {
            Some(handle) => Ok(Self { kernel, handle }),
            None => {
                let error = kernel.last_error();
                let kind = match error {
                    ERROR_INVALID_PARAMETER => io::ErrorKind::NotFound,
                    ERROR_ACCESS_DENIED => io::ErrorKind::PermissionDenied,
                    _ => io::ErrorKind::Other,
                };
                Err(io::Error::new(
                    kind,
                    format!("Cannot watch process {pid}: error {error}"),
                ))
            }
        }
    }

    /// `true` while the process has not exited. Never blocks.
    pub fn is_running(&mut self) -> bool {
        self.kernel.wait(self.handle, 0) == WAIT_TIMEOUT
    }

    pub fn kernel_mut(&mut self) -> &mut K {
        &mut self.kernel
    }
}

impl<K: Kernel> Drop for WatchedProcess<K> {
    fn drop(&mut self) {
        self.kernel.close_handle(self.handle);
    }
}

/// `path` with `..`, `.` and links resolved, in the plain form Windows shows (no `\\?\`).
pub fn canonical_path(path: &Path) -> io::Result<PathBuf> {
    std::fs::canonicalize(path).map(without_verbatim_prefix)
}

/// Turns `\\?\C:\x` into `C:\x` and `\\?\UNC\server\x` into `\\server\x`.
pub fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

pub struct WindowsProcessApi<K: Kernel> {
    kernel: K,
}

impl<K: Kernel> WindowsProcessApi<K> {
    pub fn new(kernel: K) -> Self {
        Self { kernel }
    }

    pub fn kernel(&self) -> &K {
        &self.kernel
    }

    fn with_process<T>(
        &mut self,
        access: u32,
        pid: u32,
        work: impl FnOnce(&mut K, Handle) -> T,
    ) -> Result<T, u32> {
        let Some(handle) = self.kernel.open_process(access, pid) else {
            return Err(self.kernel.last_error());
        };
        let outcome = work(&mut self.kernel, handle);
        self.kernel.close_handle(handle);
        Ok(outcome)
    }
}

fn read_command_line<K: Kernel>(kernel: &mut K, process: Handle) -> Option<String> {
    let mut size = COMMAND_LINE_START_BYTES;
    while size <= COMMAND_LINE_LIMIT_BYTES {
        match kernel.query_command_line(process, size) {
            CommandLineQuery::Text(text) => return Some(text),
            CommandLineQuery::TooSmall { needed } => size = needed.max(size * 2),
            CommandLineQuery::Failed => return None,
        }
    }
    None
}

fn list_snapshot<K: Kernel>(kernel: &mut K, snapshot: Handle) -> io::Result<Vec<ProcessInfo>> {
    let mut found = Vec::new();
    let mut entry = kernel.first_process(snapshot);
    while let Some(process) = entry {
        found.push(process);
        entry = kernel.next_process(snapshot);
    }
    let error = kernel.last_error();
    if error != ERROR_NO_MORE_FILES {
        return Err(io::Error::other(format!(
            "Cannot list processes: error {error}"
        )));
    }
    Ok(found)
}

impl<K: Kernel> ProcessSystem for WindowsProcessApi<K> {
    fn list_processes(&mut self) -> io::Result<Vec<ProcessInfo>> {
        let Some(snapshot) = self.kernel.snapshot_processes() else {
            return Err(io::Error::other(format!(
                "Cannot list processes: error {}",
                self.kernel.last_error()
            )));
        };
        let listed = list_snapshot(&mut self.kernel, snapshot);
        self.kernel.close_handle(snapshot);
        listed
    }

    fn image_path(&mut self, pid: u32) -> Option<String> {
        self.with_process(PROCESS_QUERY_LIMITED_INFORMATION, pid, |kernel, handle| {
            kernel.image_name(handle)
        })
        .ok()
        .flatten()
    }

    fn command_line(&mut self, pid: u32) -> io::Result<Option<Vec<String>>> {
        let read = self.with_process(PROCESS_QUERY_LIMITED_INFORMATION, pid, read_command_line);
        let Ok(Some(text)) = read else {
            return Ok(None);
        };
        // An empty line would make CommandLineToArgvW return the caller's own path.
        if text.trim().is_empty() {
            return Ok(Some(Vec::new()));
        }
        match self.kernel.split_command_line(&text) {
            Some(arguments) => Ok(Some(arguments)),
            None => Err(io::Error::other(format!(
                "Cannot split a command line: error {}",
                self.kernel.last_error()
            ))),
        }
    }

    fn kill(&mut self, pid: u32) -> io::Result<bool> {
        let outcome = self.with_process(PROCESS_TERMINATE | SYNCHRONIZE, pid, |kernel, handle| {
            if kernel.terminate(handle) {
                return Ok(true);
            }
            let error = kernel.last_error();
            // Terminating a process that is already exiting fails with access denied.
            if kernel.wait(handle, 0) == WAIT_OBJECT_0 {
                return Ok(false);
            }
            Err(io::Error::other(format!(
                "Cannot terminate process {pid}: error {error}"
            )))
        });
        match outcome {
            Ok(killed) => killed,
            Err(ERROR_INVALID_PARAMETER) => Ok(false),
            Err(error) => Err(io::Error::other(format!(
                "Cannot open process {pid}: error {error}"
            ))),
        }
    }

    fn wait_gone(&mut self, pids: &[u32], timeout: Duration) -> Vec<u32> {
        let deadline = Instant::now() + timeout;
        let mut alive = Vec::new();
        for &pid in pids {
            let waited = self.with_process(SYNCHRONIZE, pid, |kernel, handle| {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let milliseconds = u32::try_from(remaining.as_millis()).unwrap_or(u32::MAX);
                kernel.wait(handle, milliseconds)
            });
            let gone = match waited {
                Ok(result) => result == WAIT_OBJECT_0,
                Err(error) => error == ERROR_INVALID_PARAMETER,
            };
            if !gone {
                alive.push(pid);
            }
        }
        alive
    }
}

/// Starts `exe` detached from this process, so it outlives Dongleless.
pub fn launch_detached(exe: &Path, arguments: &[String], directory: &Path) -> io::Result<()> {
    let mut command = std::process::Command::new(exe);
    command.args(arguments).current_dir(directory);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(DETACHED_PROCESS);
    }
    command.spawn().map(drop)
}

#[cfg(windows)]
pub use system::{SystemKernel, set_efficiency_mode, system_processes};

/// A held handle to one live process, checked without a process snapshot.
#[cfg(windows)]
pub struct ProcessWatch(std::cell::RefCell<WatchedProcess<SystemKernel>>);

#[cfg(windows)]
impl ProcessWatch {
    pub fn open(pid: u32) -> io::Result<ProcessWatch> {
        WatchedProcess::open_with(SystemKernel::default(), pid)
            .map(|watched| ProcessWatch(std::cell::RefCell::new(watched)))
    }

    /// `true` while the process has not exited. Never blocks.
    pub fn is_running(&self) -> bool {
        self.0.borrow_mut().is_running()
    }
}

/// Waits up to `timeout` for `pid` to exit; `true` once it is gone.
#[cfg(windows)]
pub fn wait_for_exit(pid: u32, timeout: Duration) -> bool {
    system_processes().wait_gone(&[pid], timeout).is_empty()
}

#[cfg(windows)]
mod system {
    use super::{CommandLineQuery, Handle, Kernel, ProcessInfo, WindowsProcessApi};
    use windows_sys::Wdk::System::Threading::{
        NtQueryInformationProcess, ProcessCommandLineInformation,
    };
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree, UNICODE_STRING,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, QueryFullProcessImageNameW,
        SetProcessInformation, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
    const STATUS_BUFFER_TOO_SMALL: i32 = 0xC000_0023_u32 as i32;
    const STATUS_BUFFER_OVERFLOW: i32 = 0x8000_0005_u32 as i32;
    const LONG_PATH: usize = 32768;
    const IMAGE_NAME_START: usize = 512;

    /// Asks Windows to run this process with EcoQoS (efficiency mode).
    pub fn set_efficiency_mode() -> std::io::Result<()> {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing; `state`
        // is a valid PROCESS_POWER_THROTTLING_STATE and the size passed is its exact size.
        let applied = unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                std::ptr::from_ref(&state).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        };
        if applied == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn system_processes() -> WindowsProcessApi<SystemKernel> {
        WindowsProcessApi::new(SystemKernel::default())
    }

    /// kernel32, ntdll and shell32, with the last error captured right after each failed call.
    #[derive(Default)]
    pub struct SystemKernel {
        error: u32,
    }

    impl SystemKernel {
        fn capture_error(&mut self) {
            // SAFETY: GetLastError only reads the calling thread's last-error value.
            self.error = unsafe { GetLastError() };
        }

        fn process_entry(&mut self, snapshot: Handle, first: bool) -> Option<ProcessInfo> {
            // SAFETY: PROCESSENTRY32W is plain data, for which all zero bytes are valid.
            let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            // SAFETY: the snapshot handle came from CreateToolhelp32Snapshot and is still
            // open; `entry` is a valid, writable PROCESSENTRY32W with dwSize set.
            let found = unsafe {
                if first {
                    Process32FirstW(snapshot as HANDLE, &mut entry)
                } else {
                    Process32NextW(snapshot as HANDLE, &mut entry)
                }
            };
            if found == 0 {
                self.capture_error();
                return None;
            }
            let length = entry
                .szExeFile
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExeFile.len());
            Some(ProcessInfo {
                pid: entry.th32ProcessID,
                name: String::from_utf16_lossy(&entry.szExeFile[..length]),
            })
        }
    }

    impl Kernel for SystemKernel {
        fn last_error(&self) -> u32 {
            self.error
        }

        fn snapshot_processes(&mut self) -> Option<Handle> {
            // SAFETY: CreateToolhelp32Snapshot takes plain values and returns a handle we own.
            let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
                self.capture_error();
                return None;
            }
            Some(snapshot as Handle)
        }

        fn first_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
            self.process_entry(snapshot, true)
        }

        fn next_process(&mut self, snapshot: Handle) -> Option<ProcessInfo> {
            self.process_entry(snapshot, false)
        }

        fn open_process(&mut self, access: u32, pid: u32) -> Option<Handle> {
            // SAFETY: OpenProcess takes plain values and returns a handle we own, or null.
            let handle = unsafe { OpenProcess(access, 0, pid) };
            if handle.is_null() {
                self.capture_error();
                return None;
            }
            Some(handle as Handle)
        }

        fn close_handle(&mut self, handle: Handle) {
            // SAFETY: every handle given here was opened by this kernel and is closed once.
            unsafe { CloseHandle(handle as HANDLE) };
        }

        fn image_name(&mut self, process: Handle) -> Option<String> {
            let mut capacity = IMAGE_NAME_START;
            loop {
                let mut buffer = vec![0u16; capacity];
                let mut size = capacity as u32;
                // SAFETY: `buffer` holds `size` writable UTF-16 units and `size` is a valid
                // u32; the handle is an open process handle with query access.
                let found = unsafe {
                    QueryFullProcessImageNameW(
                        process as HANDLE,
                        PROCESS_NAME_WIN32,
                        buffer.as_mut_ptr(),
                        &mut size,
                    )
                };
                if found != 0 {
                    let length = (size as usize).min(buffer.len());
                    return Some(String::from_utf16_lossy(&buffer[..length]));
                }
                self.capture_error();
                if self.error != ERROR_INSUFFICIENT_BUFFER || capacity >= LONG_PATH {
                    return None;
                }
                capacity = (capacity * 4).min(LONG_PATH);
            }
        }

        fn terminate(&mut self, process: Handle) -> bool {
            // SAFETY: the handle is an open process handle with terminate access.
            let terminated = unsafe { TerminateProcess(process as HANDLE, 1) };
            if terminated == 0 {
                self.capture_error();
                return false;
            }
            true
        }

        fn wait(&mut self, handle: Handle, milliseconds: u32) -> u32 {
            // SAFETY: the handle is an open process handle with synchronize access.
            unsafe { WaitForSingleObject(handle as HANDLE, milliseconds) }
        }

        fn query_command_line(&mut self, process: Handle, buffer_bytes: usize) -> CommandLineQuery {
            let words = buffer_bytes.div_ceil(8).max(1);
            let mut buffer = vec![0u64; words];
            let length = (words * 8) as u32;
            let mut needed = 0u32;
            // SAFETY: `buffer` is `length` writable bytes, 8-byte aligned for UNICODE_STRING;
            // `needed` is a valid u32; the handle has query access.
            let status = unsafe {
                NtQueryInformationProcess(
                    process as HANDLE,
                    ProcessCommandLineInformation,
                    buffer.as_mut_ptr().cast(),
                    length,
                    &mut needed,
                )
            };
            if [
                STATUS_INFO_LENGTH_MISMATCH,
                STATUS_BUFFER_TOO_SMALL,
                STATUS_BUFFER_OVERFLOW,
            ]
            .contains(&status)
            {
                return CommandLineQuery::TooSmall {
                    needed: needed as usize,
                };
            }
            if status < 0 {
                return CommandLineQuery::Failed;
            }
            // SAFETY: on success the buffer starts with a UNICODE_STRING, and the buffer is
            // aligned and large enough for it.
            let header = unsafe { &*buffer.as_ptr().cast::<UNICODE_STRING>() };
            if header.Buffer.is_null() || header.Length == 0 {
                return CommandLineQuery::Text(String::new());
            }
            // SAFETY: the header's Buffer points inside `buffer`, which is still alive, at
            // `Length` bytes of UTF-16 text.
            let units = unsafe {
                std::slice::from_raw_parts(header.Buffer, usize::from(header.Length) / 2)
            };
            CommandLineQuery::Text(String::from_utf16_lossy(units))
        }

        fn split_command_line(&mut self, text: &str) -> Option<Vec<String>> {
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let mut count = 0i32;
            // SAFETY: `wide` is a NUL-terminated UTF-16 string and `count` a valid i32.
            let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut count) };
            if argv.is_null() {
                self.capture_error();
                return None;
            }
            let count = usize::try_from(count).unwrap_or(0);
            let arguments = (0..count)
                .map(|index| {
                    // SAFETY: argv holds `count` pointers, each to a NUL-terminated UTF-16
                    // string, valid until LocalFree below.
                    unsafe {
                        let argument = *argv.add(index);
                        let mut length = 0;
                        while *argument.add(length) != 0 {
                            length += 1;
                        }
                        String::from_utf16_lossy(std::slice::from_raw_parts(argument, length))
                    }
                })
                .collect();
            // SAFETY: argv was allocated by CommandLineToArgvW and is freed exactly once.
            unsafe { LocalFree(argv.cast()) };
            Some(arguments)
        }
    }
}
