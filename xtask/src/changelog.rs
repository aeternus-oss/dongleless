//! Reads and updates `CHANGELOG.md`, kept in the Keep a Changelog format: an `## [Unreleased]`
//! section, then one `## [x.y.z] - yyyy-mm-dd` section per release and compare links at the end.

use std::fmt;

/// The changelog file at the repository root.
pub const FILE: &str = "CHANGELOG.md";

const UNRELEASED_HEADING: &str = "## [Unreleased]";
const UNRELEASED_LINK: &str = "[Unreleased]: ";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The version is not a release version such as 1.2.3.
    Version(String),
    /// No dated `## [version] - date` heading.
    MissingSection(String),
    /// The heading is there, but nothing is written under it.
    EmptySection(String),
    /// The release already has a section.
    AlreadyReleased(String),
    /// The changelog has no `## [Unreleased]` heading.
    MissingUnreleased,
    /// Nothing is written under `## [Unreleased]`.
    EmptyUnreleased,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Version(version) => write!(
                formatter,
                "{version:?} is not a release version such as 1.2.3"
            ),
            Error::MissingSection(version) => write!(
                formatter,
                "{FILE} has no \"## [{version}] - <date>\" section for version {version}"
            ),
            Error::EmptySection(version) => write!(
                formatter,
                "the {FILE} section of version {version} is empty"
            ),
            Error::AlreadyReleased(version) => {
                write!(
                    formatter,
                    "{FILE} already has a section for version {version}"
                )
            }
            Error::MissingUnreleased => {
                write!(formatter, "{FILE} has no \"{UNRELEASED_HEADING}\" section")
            }
            Error::EmptyUnreleased => write!(
                formatter,
                "the \"{UNRELEASED_HEADING}\" section of {FILE} is empty: write the changes first"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Whether `version` is a stable release version: three dot-separated numbers.
pub fn is_release_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

/// The text of the dated section of `version`, without its heading, trimmed.
pub fn section(changelog: &str, version: &str) -> Result<String, Error> {
    if !is_release_version(version) {
        return Err(Error::Version(version.to_string()));
    }
    let lines: Vec<&str> = changelog.lines().collect();
    let start = lines
        .iter()
        .position(|line| is_dated_heading(line, version))
        .ok_or_else(|| Error::MissingSection(version.to_string()))?;
    let body = section_body(&lines[start + 1..]);
    if body.is_empty() {
        return Err(Error::EmptySection(version.to_string()));
    }
    Ok(body)
}

/// Moves the `[Unreleased]` text into a new `## [version] - date` section, leaves an empty
/// `[Unreleased]` section, and points the compare links at the new tag. `previous` is the
/// version this release follows, or `None` for the first release.
pub fn prepare(
    changelog: &str,
    version: &str,
    previous: Option<&str>,
    date: &str,
    repository_url: &str,
) -> Result<String, Error> {
    if !is_release_version(version) {
        return Err(Error::Version(version.to_string()));
    }
    let lines: Vec<&str> = changelog.lines().collect();
    if lines
        .iter()
        .any(|line| line.trim_end() == format!("## [{version}]") || is_dated_heading(line, version))
    {
        return Err(Error::AlreadyReleased(version.to_string()));
    }
    let unreleased = lines
        .iter()
        .position(|line| line.trim_end() == UNRELEASED_HEADING)
        .ok_or(Error::MissingUnreleased)?;
    if section_body(&lines[unreleased + 1..]).is_empty() {
        return Err(Error::EmptyUnreleased);
    }
    let unreleased_link = format!("{UNRELEASED_LINK}{repository_url}/compare/v{version}...HEAD");
    let release_link = match previous {
        Some(previous) => format!("[{version}]: {repository_url}/compare/v{previous}...v{version}"),
        None => format!("[{version}]: {repository_url}/releases/tag/v{version}"),
    };
    let mut output: Vec<String> = Vec::with_capacity(lines.len() + 4);
    let mut linked = false;
    for (index, line) in lines.iter().enumerate() {
        if index == unreleased {
            output.push(UNRELEASED_HEADING.to_string());
            output.push(String::new());
            output.push(format!("## [{version}] - {date}"));
        } else if line.starts_with(UNRELEASED_LINK) {
            output.push(unreleased_link.clone());
            output.push(release_link.clone());
            linked = true;
        } else {
            output.push((*line).to_string());
        }
    }
    if !linked {
        while output.last().is_some_and(|line| line.trim().is_empty()) {
            output.pop();
        }
        output.push(String::new());
        output.push(unreleased_link);
        output.push(release_link);
    }
    Ok(output.join("\n") + "\n")
}

fn is_dated_heading(line: &str, version: &str) -> bool {
    line.strip_prefix(&format!("## [{version}] - "))
        .is_some_and(|date| !date.trim().is_empty())
}

/// The trimmed lines up to the next `## ` heading or the first compare link.
fn section_body(lines: &[&str]) -> String {
    let body: Vec<&str> = lines
        .iter()
        .take_while(|line| !line.starts_with("## ") && !is_link_definition(line))
        .copied()
        .collect();
    body.join("\n").trim().to_string()
}

fn is_link_definition(line: &str) -> bool {
    line.starts_with('[') && line.contains("]: ")
}
