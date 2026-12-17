//! Describe how Lovense Connect is built and where it reaches the dongle, without touching it.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::cdp::{CdpDebugger, Debugger};
use crate::connect::{CONNECT_IMAGE_NAME, ConnectProcesses};

const REPORT_NAME: &str = "connect-inspection.json";
const FUSE_SENTINEL: &[u8] = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX";
/// Electron's FuseV1Options, in wire order.
const FUSE_NAMES: [&str; 8] = [
    "RunAsNode",
    "EnableCookieEncryption",
    "EnableNodeOptionsEnvironmentVariable",
    "EnableNodeCliInspectArguments",
    "EnableEmbeddedAsarIntegrityValidation",
    "OnlyLoadAppFromAsar",
    "LoadBrowserProcessSpecificV8Snapshot",
    "GrantFileProtocolExtraPrivileges",
];
const VERSION_SIGNATURE: [u8; 4] = 0xFEEF_04BD_u32.to_le_bytes();
/// Bytes after the version signature through the file version's least significant word.
const VERSION_TAIL: usize = 12;
/// The fuse version and wire length bytes, then the longest wire a length byte allows.
const FUSE_TAIL: usize = 2 + u8::MAX as usize;
const READ_CHUNK: usize = 64 * 1024;
const ASAR_HEADER_LIMIT: u32 = 64 * 1024 * 1024;
const SERIAL_HINT: &str = "serial";
const ELECTRON_LICENSE: &str = "LICENSE.electron.txt";
const NOT_INSTALLED_HINT: &str = "Connect is not installed for this user.";
const NO_PORT_HINT: &str = "Connect has no debugging port. Start Dongleless, which restarts \
                            Connect once with one, then run inspect-connect again.";
/// Read-only: only typeof checks, property reads and key listings; getters are never invoked.
pub const INSPECT_EXPRESSION: &str = r#"(function(){
function attempt(read){try{return read()}catch(error){return "error: "+error}}
function functionNames(object){
var names=[];
for(var level=object;level&&level!==Object.prototype;level=Object.getPrototypeOf(level)){
Object.getOwnPropertyNames(level).forEach(function(name){
var descriptor=Object.getOwnPropertyDescriptor(level,name);
if(descriptor&&typeof descriptor.value==="function"&&/serial|dongle|port|usb/i.test(name)&&names.indexOf(name)<0)names.push(name);
});
}
return names;
}
return {
require:typeof require,
process:typeof process,
versions:attempt(function(){return typeof process==="object"&&process&&process.versions?JSON.parse(JSON.stringify(process.versions)):null}),
nw:typeof nw,
userAgent:attempt(function(){return typeof navigator==="object"?navigator.userAgent:null}),
serialModules:attempt(function(){return typeof require==="function"&&require.cache?Object.keys(require.cache).filter(function(key){return /serial/i.test(key)}):null}),
toyFunctions:attempt(function(){return typeof hy==="object"&&hy&&hy.toy?functionNames(hy.toy):null})
};
})()"#;

/// Runs `inspect-connect`: writes the report under `%LOCALAPPDATA%`, prints it and
/// returns the exit code.
pub fn run(arguments: &[String]) -> i32 {
    if !arguments.is_empty() {
        eprintln!("inspect-connect takes no arguments");
        return 2;
    }
    match write_and_print() {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

/// The report on the Connect install in `folder`, as indented JSON. Never writes,
/// closes or starts anything.
pub fn report(folder: &Path) -> String {
    let mut processes = platform_processes(folder);
    let report = inspect_connect(folder, &mut processes, &mut CdpDebugger);
    format!("{report:#}")
}

/// Reads Connect's files and, if it has a debugging port, its pages.
pub fn inspect_connect(
    folder: &Path,
    processes: &mut impl ConnectProcesses,
    debugger: &mut impl Debugger,
) -> Value {
    let installed = folder.join(CONNECT_IMAGE_NAME).is_file();
    let mut report = Map::new();
    report.insert("install_path".into(), json!(folder.to_string_lossy()));
    report.insert("installed".into(), json!(installed));
    let page_part = if installed {
        report.extend(file_part(folder));
        page_part(processes, debugger)
    } else {
        unavailable(NOT_INSTALLED_HINT)
    };
    report.extend(page_part);
    Value::Object(report)
}

fn write_and_print() -> Result<(), String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or("LOCALAPPDATA is not set")?;
    let folder = local_app_data.join("Lovense").join("Connect");
    let report = report(&folder);
    let path = local_app_data.join("Dongleless").join(REPORT_NAME);
    write_report(&path, &report)
        .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
    writeln!(io::stdout(), "{report}")
        .map_err(|error| format!("Cannot print the report: {error}"))?;
    if !folder.is_dir() {
        return Err(format!(
            "Lovense Connect is not installed for this user: there is no folder {}",
            folder.display()
        ));
    }
    Ok(())
}

fn write_report(path: &Path, report: &str) -> io::Result<()> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    fs::write(path, report)
}

#[cfg(windows)]
fn platform_processes(folder: &Path) -> impl ConnectProcesses + use<> {
    let local_app_data = folder.parent().and_then(Path::parent);
    crate::connect::WindowsConnectProcesses::new(local_app_data, crate::win32::system_processes())
}

/// Connect only runs on Windows, so elsewhere there is never a process to attach to.
#[cfg(not(windows))]
fn platform_processes(_folder: &Path) -> impl ConnectProcesses + use<> {
    NoProcesses
}

#[cfg(not(windows))]
struct NoProcesses;

#[cfg(not(windows))]
impl ConnectProcesses for NoProcesses {
    fn is_installed(&mut self) -> bool {
        false
    }

    fn running(&mut self) -> io::Result<Vec<crate::connect::ConnectProcess>> {
        Ok(Vec::new())
    }

    fn close(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn start(&mut self, _debugging_port: u16) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn file_part(folder: &Path) -> Map<String, Value> {
    let scanned = fs::File::open(folder.join(CONNECT_IMAGE_NAME)).and_then(|file| {
        scan(
            file,
            [
                (&VERSION_SIGNATURE[..], VERSION_TAIL),
                (FUSE_SENTINEL, FUSE_TAIL),
            ],
        )
    });
    let (version, electron) = match scanned {
        Ok([version_block, fuse_block]) => (
            version_block.as_deref().and_then(file_version),
            electron(fuse_block.as_deref(), folder),
        ),
        Err(error) => (None, json!(format!("unreadable: {error}"))),
    };
    Map::from_iter([
        ("version".into(), json!(version)),
        ("electron".into(), electron),
        ("serial_hints".into(), json!(serial_hints(folder))),
    ])
}

/// For each `(needle, tail)`, the bytes from the needle's first occurrence through `tail`
/// more bytes (fewer at the end of the input), reading `reader` a chunk at a time.
fn scan<const N: usize>(
    mut reader: impl Read,
    needles: [(&[u8], usize); N],
) -> io::Result<[Option<Vec<u8>>; N]> {
    let mut found: [Option<Vec<u8>>; N] = std::array::from_fn(|_| None);
    let mut search_from = [0usize; N];
    let mut window = Vec::new();
    let mut chunk = vec![0u8; READ_CHUNK];
    loop {
        let read = read_some(&mut reader, &mut chunk)?;
        let at_end = read == 0;
        window.extend_from_slice(&chunk[..read]);
        for (index, &(needle, tail)) in needles.iter().enumerate() {
            if found[index].is_some() {
                continue;
            }
            let from = search_from[index];
            match find(&window[from..], needle) {
                Some(position) => {
                    let start = from + position;
                    let end = start + needle.len() + tail;
                    if end <= window.len() || at_end {
                        found[index] = Some(window[start..end.min(window.len())].to_vec());
                    } else {
                        search_from[index] = start;
                    }
                }
                None => {
                    let overlap = window.len().saturating_sub(needle.len() - 1);
                    search_from[index] = overlap.max(from);
                }
            }
        }
        if at_end || found.iter().all(Option::is_some) {
            return Ok(found);
        }
        let keep_from = (0..N)
            .filter(|&index| found[index].is_none())
            .map(|index| search_from[index])
            .min()
            .unwrap_or(window.len());
        window.drain(..keep_from);
        for from in &mut search_from {
            *from = from.saturating_sub(keep_from);
        }
    }
}

fn read_some(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    loop {
        match reader.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The file version from a VS_FIXEDFILEINFO block that starts with its signature.
fn file_version(block: &[u8]) -> Option<String> {
    let most = read_u32(block, 8)?;
    let least = read_u32(block, 12)?;
    Some(format!(
        "{}.{}.{}.{}",
        most >> 16,
        most & 0xFFFF,
        least >> 16,
        least & 0xFFFF
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let word = bytes.get(offset..offset + 4)?;
    word.try_into().ok().map(u32::from_le_bytes)
}

/// The fuses, or what the folder says: Electron older than 12 carries none.
fn electron(fuse_block: Option<&[u8]>, folder: &Path) -> Value {
    fuse_block.and_then(fuses).unwrap_or_else(|| {
        if folder.join(ELECTRON_LICENSE).is_file() {
            json!("Electron without fuses")
        } else {
            json!("not Electron")
        }
    })
}

/// The fuses from a block that starts with the fuse sentinel.
fn fuses(block: &[u8]) -> Option<Value> {
    let header = FUSE_SENTINEL.len();
    let &[version, length] = block.get(header..header + 2)? else {
        return None;
    };
    let rest = &block[header + 2..];
    let wire: String = rest
        .iter()
        .take(usize::from(length))
        .map(|&byte| {
            if byte.is_ascii() {
                char::from(byte)
            } else {
                char::REPLACEMENT_CHARACTER
            }
        })
        .collect();
    let fuses: Map<String, Value> = wire
        .chars()
        .enumerate()
        .map(|(index, state)| {
            let name = FUSE_NAMES
                .get(index)
                .map_or_else(|| format!("Fuse{index}"), ToString::to_string);
            (name, json!(fuse_state(state)))
        })
        .collect();
    Some(json!({"fuse_version": version, "fuse_wire": wire, "fuses": fuses}))
}

fn fuse_state(state: char) -> String {
    match state {
        '0' => "disabled".into(),
        '1' => "enabled".into(),
        'r' => "removed".into(),
        other => other.into(),
    }
}

/// Native modules and serial-related files under `resources`, sorted.
fn serial_hints(folder: &Path) -> BTreeSet<String> {
    let mut hints = BTreeSet::new();
    let resources = folder.join("resources");
    if resources.is_dir() {
        collect_hints(&resources, "", &mut hints);
    }
    hints
}

fn collect_hints(directory: &Path, prefix: &str, hints: &mut BTreeSet<String>) {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!("Cannot list {}: {error}", directory.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let relative = format!("{prefix}{}", entry.file_name().to_string_lossy());
        // A linked directory is not entered, so that a link cycle cannot recurse forever.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            collect_hints(&path, &format!("{relative}/"), hints);
        } else if path.is_file() {
            if has_extension(&path, "asar") {
                hints.extend(
                    asar_entries(&path)
                        .into_iter()
                        .filter(|inner| {
                            let inner = inner.to_lowercase();
                            inner.ends_with(".node") || inner.contains(SERIAL_HINT)
                        })
                        .map(|inner| format!("{relative}/{inner}")),
                );
            }
            if has_extension(&path, "node") || relative.to_lowercase().contains(SERIAL_HINT) {
                hints.insert(relative);
            }
        }
    }
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

/// File paths listed in an asar archive's JSON header, or none if it cannot be read.
fn asar_entries(path: &Path) -> Vec<String> {
    let mut entries = Vec::new();
    if let Some(files) = asar_header(path)
        .as_ref()
        .and_then(|header| header.get("files"))
        .and_then(Value::as_object)
    {
        walk_asar(files, "", &mut entries);
    }
    entries
}

fn asar_header(path: &Path) -> Option<Value> {
    let mut archive = fs::File::open(path).ok()?;
    let mut prefix = [0; 16];
    archive.read_exact(&mut prefix).ok()?;
    let text_length = read_u32(&prefix, 12)?;
    if text_length > ASAR_HEADER_LIMIT {
        return None;
    }
    let mut text = Vec::new();
    archive
        .take(u64::from(text_length))
        .read_to_end(&mut text)
        .ok()?;
    serde_json::from_slice(&text).ok()
}

fn walk_asar(files: &Map<String, Value>, prefix: &str, entries: &mut Vec<String>) {
    for (name, entry) in files {
        let path = format!("{prefix}{name}");
        match entry.get("files").and_then(Value::as_object) {
            Some(nested) => walk_asar(nested, &format!("{path}/"), entries),
            None => entries.push(path),
        }
    }
}

fn page_part(
    processes: &mut impl ConnectProcesses,
    debugger: &mut impl Debugger,
) -> Map<String, Value> {
    let running = match processes.running() {
        Ok(running) => running,
        Err(error) => return unavailable(&format!("Cannot list Connect's processes: {error}")),
    };
    let Some(port) = running.iter().find_map(|found| found.debugging_port) else {
        return unavailable(NO_PORT_HINT);
    };
    let cdp = match debugger.pages(port) {
        Ok(pages) => {
            let pages: Vec<Value> = pages
                .iter()
                .map(|page| inspect_page(debugger, port, page))
                .collect();
            json!({"port": port, "pages": pages})
        }
        Err(error) => json!({"port": port, "error": error.to_string()}),
    };
    Map::from_iter([("cdp".into(), cdp)])
}

fn inspect_page(debugger: &mut impl Debugger, port: u16, page: &str) -> Value {
    match debugger.evaluate(port, page, INSPECT_EXPRESSION) {
        Ok(result) => json!({"page": page, "result": result}),
        Err(error) => json!({"page": page, "error": error.to_string()}),
    }
}

fn unavailable(hint: &str) -> Map<String, Value> {
    Map::from_iter([
        ("cdp".into(), json!("unavailable")),
        ("cdp_hint".into(), json!(hint)),
    ])
}
