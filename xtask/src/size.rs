//! Fails a release program that is larger than the size the spec allows, or that needs
//! the Visual C++ runtime to be installed.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The DLL name prefixes of the Visual C++ runtime, which a program that links it
/// statically never imports.
const VC_RUNTIME_PREFIXES: [&str; 2] = ["vcruntime", "msvcp"];

/// 6 MiB: the largest `Dongleless.exe` a release may ship.
pub const MAX_PROGRAM_BYTES: u64 = 6 * 1024 * 1024;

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
        libraries: Vec<String>,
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
            Error::VcRuntime { path, libraries } => write!(
                formatter,
                "{} imports the VC runtime: {}",
                path.display(),
                libraries.join(", ")
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The size of the program at `path` in bytes, or an error when it is larger than `limit`
/// or imports the Visual C++ runtime.
pub fn check(path: &Path, limit: u64) -> Result<u64, Error> {
    let bytes = fs::metadata(path)
        .map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    if bytes > limit {
        return Err(Error::TooLarge {
            path: path.to_path_buf(),
            bytes,
            limit,
        });
    }
    check_imports(path)?;
    Ok(bytes)
}

/// Fails a program that imports a Visual C++ runtime DLL, at load or on first use.
fn check_imports(path: &Path) -> Result<(), Error> {
    let program = fs::read(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let mut libraries = imported_libraries(&program).ok_or_else(|| Error::NotAProgram {
        path: path.to_path_buf(),
    })?;
    libraries.retain(|library| {
        let library = library.to_ascii_lowercase();
        VC_RUNTIME_PREFIXES
            .iter()
            .any(|prefix| library.starts_with(prefix))
    });
    if libraries.is_empty() {
        Ok(())
    } else {
        Err(Error::VcRuntime {
            path: path.to_path_buf(),
            libraries,
        })
    }
}

/// The DLL names in the import and delay-load import tables of a PE file, or `None` when
/// the file is not one or is cut short.
fn imported_libraries(program: &[u8]) -> Option<Vec<String>> {
    if program.get(..2)? != b"MZ" {
        return None;
    }
    let pe = read_u32(program, 0x3c)? as usize;
    if program.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let section_count = usize::from(read_u16(program, pe + 6)?);
    let optional = pe + 24;
    let optional_size = usize::from(read_u16(program, pe + 20)?);
    // PE32 and PE32+ put the data directories at different offsets.
    let directories = match read_u16(program, optional)? {
        0x10b => optional + 96,
        0x20b => optional + 112,
        _ => return None,
    };
    let directory_count = read_u32(program, directories - 4)? as usize;
    let sections = (0..section_count)
        .map(|index| Section::read(program, optional + optional_size + index * 40))
        .collect::<Option<Vec<_>>>()?;
    let offset = |rva: u32| sections.iter().find_map(|section| section.offset(rva));

    let mut libraries = Vec::new();
    // (directory index, descriptor size, offset of the name's address in a descriptor)
    for (directory, size, name_field) in [(1, 20, 12), (13, 32, 4)] {
        if directory >= directory_count {
            continue;
        }
        let table = read_u32(program, directories + directory * 8)?;
        if table == 0 {
            continue;
        }
        let mut descriptor = offset(table)?;
        loop {
            let name = read_u32(program, descriptor + name_field)?;
            if name == 0 {
                break;
            }
            let bytes = program.get(offset(name)?..)?;
            let length = bytes.iter().position(|&byte| byte == 0)?;
            libraries.push(String::from_utf8_lossy(&bytes[..length]).into_owned());
            descriptor += size;
        }
    }
    Some(libraries)
}

struct Section {
    address: u32,
    size: u32,
    file_offset: u32,
}

impl Section {
    fn read(program: &[u8], header: usize) -> Option<Self> {
        Some(Self {
            address: read_u32(program, header + 12)?,
            size: read_u32(program, header + 16)?,
            file_offset: read_u32(program, header + 20)?,
        })
    }

    fn offset(&self, rva: u32) -> Option<usize> {
        let within = rva.checked_sub(self.address)?;
        (within < self.size).then(|| self.file_offset as usize + within as usize)
    }
}

fn read_u16(program: &[u8], at: usize) -> Option<u16> {
    let bytes = program.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn read_u32(program: &[u8], at: usize) -> Option<u32> {
    let bytes = program.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}
