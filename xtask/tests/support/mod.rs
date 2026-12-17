#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    xtask::repository_root()
}

/// Reads a repository file as text with `\n` line ends, as Python's `read_text` does.
pub fn read(relative: &str) -> String {
    read_path(&root().join(relative))
}

pub fn read_path(path: &Path) -> String {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    text.replace("\r\n", "\n")
}

pub fn script() -> String {
    read("installer/dongleless.iss")
}

pub fn workflow() -> String {
    read(".github/workflows/build.yml")
}

pub fn all_workflows() -> BTreeMap<String, String> {
    let folder = root().join(".github/workflows");
    let entries = fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", folder.display()));
    entries
        .map(|entry| entry.expect("readable workflow entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yml"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, read_path(&path))
        })
        .collect()
}

/// The messages of a locale's `installer.ftl`, keyed by message name.
pub fn installer_messages(tag: &str) -> BTreeMap<String, String> {
    let text = read(&format!("locales/{tag}/installer.ftl"));
    xtask::messages::parse_ftl(&text)
        .unwrap_or_else(|error| panic!("{tag}/installer.ftl: {error}"))
        .into_iter()
        .collect()
}

/// Every run of whitespace becomes one space, so `a\n   b` reads as `a b`.
pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The value of `#define <name> "<value>"` in the installer script.
pub fn define(script: &str, name: &str) -> String {
    let prefix = format!("#define {name} ");
    let line = script
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("{name} is not defined in dongleless.iss"));
    line[prefix.len()..].trim_matches('"').to_string()
}

/// The text of `procedure <name>` or `function <name>` through its closing `end;` line.
pub fn procedure(script: &str, name: &str) -> String {
    let lines: Vec<&str> = script.lines().collect();
    let start = lines
        .iter()
        .position(|line| {
            ["procedure ", "function "].iter().any(|keyword| {
                line.strip_prefix(keyword)
                    .and_then(|rest| rest.strip_prefix(name))
                    .is_some_and(|rest| !rest.starts_with(is_word))
            })
        })
        .unwrap_or_else(|| panic!("{name} is not defined in dongleless.iss"));
    let end = lines[start..]
        .iter()
        .position(|line| *line == "end;")
        .unwrap_or_else(|| panic!("{name} has no closing end;"));
    lines[start..=start + end].join("\n")
}

/// The body of a top-level workflow job: the lines after `  <name>:` up to the next job.
pub fn job(workflow: &str, name: &str) -> String {
    let header = format!("  {name}:");
    let mut lines = workflow.lines().skip_while(|line| *line != header);
    assert!(lines.next().is_some(), "job {name} is missing");
    let body: Vec<&str> = lines
        .take_while(|line| {
            let starts_a_job = line.starts_with("  ")
                && line[2..].chars().next().is_some_and(|c| !c.is_whitespace());
            !starts_a_job
        })
        .collect();
    body.join("\n")
}

/// The text of every `run:` value, inline or block scalar.
pub fn run_blocks(workflow: &str) -> Vec<String> {
    let lines: Vec<&str> = workflow.lines().collect();
    let mut blocks = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let indent = line.len() - line.trim_start().len();
        let rest = &line[indent..];
        let rest = rest.strip_prefix("- ").unwrap_or(rest);
        let Some(inline) = rest.strip_prefix("run:") else {
            continue;
        };
        let mut body = vec![inline];
        for following in &lines[index + 1..] {
            let following_indent = following.len() - following.trim_start().len();
            if !following.trim().is_empty() && following_indent <= indent {
                break;
            }
            body.push(following);
        }
        blocks.push(body.join("\n"));
    }
    blocks
}

/// The text files under `installer/` and `.github/` that a release is built from.
pub fn shipped_text_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for folder in ["installer", ".github"] {
        collect_files(&root().join(folder), &mut files);
    }
    files.retain(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| ["iss", "py", "ps1", "yml", "txt", "md"].contains(&extension))
    });
    files.sort();
    files
}

fn collect_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", folder.display()));
    for entry in entries {
        let path = entry.expect("readable folder entry").path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}
