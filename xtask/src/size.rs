//! Fails a release program larger than the size the spec allows.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
        }
    }
}

impl std::error::Error for Error {}

/// The size of `path` in bytes, or an error when it is larger than `limit`.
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
    Ok(bytes)
}
