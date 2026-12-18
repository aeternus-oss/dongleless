//! `release-prep`: bumps the program's version in `Cargo.toml` and `Cargo.lock`, moves the
//! `[Unreleased]` changes of `CHANGELOG.md` into a dated section, and commits the three files.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::changelog;

/// The package whose version is the release version.
pub const PACKAGE: &str = "Dongleless";
/// The repository the compare links point to.
pub const REPOSITORY_URL: &str = "https://github.com/aeternus-oss/dongleless";

const MANIFEST: &str = "Cargo.toml";
const LOCK: &str = "Cargo.lock";

#[derive(Debug)]
pub enum Error {
    Changelog(changelog::Error),
    NoVersion(&'static str),
    NotNewer { current: String, version: String },
    Dirty(String),
    Git(String),
    Read { path: PathBuf, source: io::Error },
    Write { path: PathBuf, source: io::Error },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Changelog(error) => error.fmt(formatter),
            Error::NoVersion(file) => {
                write!(formatter, "{file} has no version for the {PACKAGE} package")
            }
            Error::NotNewer { current, version } => write!(
                formatter,
                "version {version} is not newer than the current version {current}"
            ),
            Error::Dirty(status) => write!(
                formatter,
                "the working tree has uncommitted changes; commit or remove them first:\n{status}"
            ),
            Error::Git(message) => write!(formatter, "git failed: {message}"),
            Error::Read { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            Error::Write { path, source } => {
                write!(formatter, "cannot write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<changelog::Error> for Error {
    fn from(error: changelog::Error) -> Self {
        Error::Changelog(error)
    }
}

/// Sets the `[package]` version of `manifest` to `version`; returns the new text and the old version.
pub fn bump_manifest(manifest: &str, version: &str) -> Result<(String, String), Error> {
    let mut in_package = false;
    let mut previous = None;
    let mut lines = Vec::new();
    for line in manifest.lines() {
        if line.starts_with('[') {
            in_package = line.trim_end() == "[package]";
        }
        match quoted_value(line, "version") {
            Some(current) if in_package && previous.is_none() => {
                previous = Some(current.to_string());
                lines.push(format!("version = \"{version}\""));
            }
            _ => lines.push(line.to_string()),
        }
    }
    let previous = previous.ok_or(Error::NoVersion(MANIFEST))?;
    Ok((rejoin(manifest, &lines), previous))
}

/// Sets the version of the [`PACKAGE`] entry of `lock` to `version`.
pub fn bump_lock(lock: &str, version: &str) -> Result<String, Error> {
    let mut lines: Vec<String> = Vec::new();
    let mut in_package = false;
    let mut bumped = false;
    for line in lock.lines() {
        if line.starts_with('[') {
            in_package = false;
        }
        if quoted_value(line, "name") == Some(PACKAGE) {
            in_package = true;
        }
        if in_package && !bumped && quoted_value(line, "version").is_some() {
            lines.push(format!("version = \"{version}\""));
            bumped = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !bumped {
        return Err(Error::NoVersion(LOCK));
    }
    Ok(rejoin(lock, &lines))
}

/// Prepares release `version` dated `date` in the repository at `root` and commits it.
/// Nothing is written unless every check passes.
pub fn prepare(root: &Path, version: &str, date: &str) -> Result<String, Error> {
    if !changelog::is_release_version(version) {
        return Err(changelog::Error::Version(version.to_string()).into());
    }
    let status = git(root, &["status", "--porcelain"])?;
    if !status.trim().is_empty() {
        return Err(Error::Dirty(status.trim_end().to_string()));
    }
    let manifest = read(&root.join(MANIFEST))?;
    let lock = read(&root.join(LOCK))?;
    let changelog_text = read(&root.join(changelog::FILE))?;
    let (manifest, previous) = bump_manifest(&manifest, version)?;
    if version_numbers(version) <= version_numbers(&previous) {
        return Err(Error::NotNewer {
            current: previous,
            version: version.to_string(),
        });
    }
    let lock = bump_lock(&lock, version)?;
    let changelog_text = changelog::prepare(
        &changelog_text,
        version,
        Some(&previous),
        date,
        REPOSITORY_URL,
    )?;
    write(&root.join(MANIFEST), &manifest)?;
    write(&root.join(LOCK), &lock)?;
    write(&root.join(changelog::FILE), &changelog_text)?;
    let message = format!("chore: 🔖 release {version}");
    git(
        root,
        &[
            "commit",
            "--quiet",
            "-m",
            &message,
            "--",
            MANIFEST,
            LOCK,
            changelog::FILE,
        ],
    )?;
    Ok(format!(
        "Committed \"{message}\": {previous} -> {version}, CHANGELOG.md dated {date}. Tag it with: git tag -s v{version} -m \"Dongleless {version}\""
    ))
}

/// Today's UTC date as `yyyy-mm-dd`.
pub fn today() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    civil_date(seconds)
}

/// The UTC calendar date of `unix_seconds` as `yyyy-mm-dd` (Howard Hinnant's civil_from_days).
pub fn civil_date(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn version_numbers(version: &str) -> Vec<u64> {
    version
        .split('.')
        .map(|part| part.parse().unwrap_or_default())
        .collect()
}

/// The quoted value of `key = "value"` on `line`.
fn quoted_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    rest.trim().strip_prefix('"')?.strip_suffix('"')
}

/// Joins `lines` with the line ending and final newline of `original`.
fn rejoin(original: &str, lines: &[String]) -> String {
    let ending = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = lines.join(ending);
    if original.ends_with('\n') {
        text.push_str(ending);
    }
    text
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })
}

fn write(path: &Path, text: &str) -> Result<(), Error> {
    fs::write(path, text).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn git(root: &Path, arguments: &[&str]) -> Result<String, Error> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(root)
        .output()
        .map_err(|error| Error::Git(error.to_string()))?;
    if !output.status.success() {
        return Err(Error::Git(format!(
            "git {}: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
