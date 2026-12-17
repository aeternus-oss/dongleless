//! Fails a release program that is larger than the spec allows or that needs the
//! Visual C++ runtime to be installed.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 6 MiB: the largest `Dongleless.exe` a release may ship.
pub const MAX_PROGRAM_BYTES: u64 = 6 * 1024 * 1024;

/// DLL name prefixes of the Visual C++ runtime, which Windows does not include.
const VC_RUNTIME: [&str; 2] = ["vcruntime", "msvcp"];

#[derive(Debug)]
pub enum Error {
    Read {
        path: PathBuf,
        source: io::Error,
    },
    TooLarge {
        path: PathBuf,
        bytes: u64,
        limit: u64,
    },
    NotAProgram {
        path: PathBuf,
    },
    VcRuntime {
        path: PathBuf,
        dlls: Vec<String>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            Error::TooLarge { path, bytes, limit } => write!(
                formatter,
                "{} is {bytes} bytes, over the limit of {limit} bytes",
                path.display()
            ),
            Error::NotAProgram { path } => {
                write!(
                    formatter,
                    "{} is not a readable Windows program",
                    path.display()
                )
            }
            Error::VcRuntime { path, dlls } => write!(
                formatter,
                "{} imports the Visual C++ runtime: {}",
                path.display(),
                dlls.join(", ")
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The size of the program at `path` in bytes, or an error when it is larger than
/// `limit` or imports a Visual C++ runtime DLL.
pub fn check(path: &Path, limit: u64) -> Result<u64, Error> {
    let read_error = |source| Error::Read {
        path: path.to_path_buf(),
        source,
    };
    let bytes = fs::metadata(path).map_err(read_error)?.len();
    if bytes > limit {
        return Err(Error::TooLarge {
            path: path.to_path_buf(),
            bytes,
            limit,
        });
    }
    let program = fs::read(path).map_err(read_error)?;
    let mut dlls = imported_dlls(&program).ok_or_else(|| Error::NotAProgram {
        path: path.to_path_buf(),
    })?;
    dlls.retain(|dll| {
        let dll = dll.to_ascii_lowercase();
        VC_RUNTIME.iter().any(|prefix| dll.starts_with(prefix))
    });
    if !dlls.is_empty() {
        return Err(Error::VcRuntime {
            path: path.to_path_buf(),
            dlls,
        });
    }
    Ok(bytes)
}

/// The DLLs a PE file imports, at load time and delayed, or `None` when it cannot
/// be read as one.
fn imported_dlls(file: &[u8]) -> Option<Vec<String>> {
    if !file.starts_with(b"MZ") {
        return None;
    }
    let signature = u32_at(file, 0x3c)? as usize;
    if file.get(signature..signature.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let optional = signature.checked_add(24)?;
    let directories = match u16_at(file, optional)? {
        0x10b => optional.checked_add(96)?,
        0x20b => optional.checked_add(112)?,
        _ => return None,
    };
    let directory_count = u32_at(file, directories - 4)?;
    let sections = Sections {
        file,
        headers: optional.checked_add(u16_at(file, signature + 20)?.into())?,
        count: u16_at(file, signature + 6)?.into(),
    };
    let mut dlls = Vec::new();
    // Directory index, descriptor size and where the descriptor holds the name.
    for (index, size, name) in [(1, 20, 12), (13, 32, 4)] {
        if index >= directory_count {
            continue;
        }
        let table = u32_at(file, directories + 8 * index as usize)?;
        if table == 0 {
            continue;
        }
        let mut descriptor = sections.offset(table)?;
        // An all-zero descriptor, whose name is therefore zero, ends the table.
        loop {
            let name_rva = u32_at(file, descriptor.checked_add(name)?)?;
            if name_rva == 0 {
                break;
            }
            dlls.push(text_at(file, sections.offset(name_rva)?)?);
            descriptor = descriptor.checked_add(size)?;
        }
    }
    Some(dlls)
}

struct Sections<'a> {
    file: &'a [u8],
    headers: usize,
    count: usize,
}

impl Sections<'_> {
    /// Where in the file the byte loaded at the virtual address `rva` is.
    fn offset(&self, rva: u32) -> Option<usize> {
        (0..self.count).find_map(|section| {
            let header = self.headers.checked_add(40 * section)?;
            let start = u32_at(self.file, header.checked_add(12)?)?;
            let length = u32_at(self.file, header.checked_add(16)?)?;
            let raw = u32_at(self.file, header.checked_add(20)?)?;
            let within = rva.checked_sub(start).filter(|within| *within < length)?;
            usize::try_from(raw.checked_add(within)?).ok()
        })
    }
}

fn u16_at(file: &[u8], at: usize) -> Option<u16> {
    let bytes = file.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(file: &[u8], at: usize) -> Option<u32> {
    let bytes = file.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn text_at(file: &[u8], at: usize) -> Option<String> {
    let rest = file.get(at..)?;
    let end = rest.iter().position(|&byte| byte == 0)?;
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}
