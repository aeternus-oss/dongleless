//! Reads `locales/*/tray.ftl` for the build script. Only the part of Fluent the
//! locales use is accepted: one-line messages, `#` comments and `{ $name }`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Each language tag with its messages sorted by key, sorted by tag.
pub type Locales = Vec<(String, Vec<(String, String)>)>;

const FALLBACK: &str = "en";

/// Every locale under `root`, each completed with the English text of what it lacks.
pub fn locales(root: &Path) -> Result<Locales, String> {
    let english = read(&root.join(FALLBACK).join("tray.ftl"))?;
    let cannot_list = |error| format!("cannot list {}: {error}", root.display());
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(root).map_err(cannot_list)? {
        let folder = entry.map_err(cannot_list)?.path();
        let file = folder.join("tray.ftl");
        if !file.is_file() {
            continue;
        }
        let tag = folder
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("{}: not a language tag", folder.display()))?;
        let mut messages = english.clone();
        messages.extend(read(&file)?);
        found.insert(tag.to_owned(), messages.into_iter().collect());
    }
    Ok(found.into_iter().collect())
}

/// The messages of one file, or the file and line that cannot be read.
fn read(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut messages = BTreeMap::new();
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fail = |problem: &str| format!("{}: line {}: {problem}", path.display(), index + 1);
        let (key, value) = message(line).map_err(fail)?;
        if messages.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(fail("the key is repeated"));
        }
    }
    Ok(messages)
}

fn message(line: &str) -> Result<(&str, &str), &'static str> {
    let (key, value) = line.split_once('=').ok_or("expected `key = value`")?;
    let (key, value) = (key.trim_end(), value.trim());
    if !key.starts_with(|c: char| c.is_ascii_alphabetic()) || !is_name(key) {
        return Err("the key is not a Fluent identifier");
    }
    if value.is_empty() {
        return Err("the message has no text");
    }
    if !has_only_variables(value) {
        return Err("only `{ $name }` may use braces");
    }
    Ok((key, value))
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
}

fn has_only_variables(value: &str) -> bool {
    let mut rest = value;
    while let Some(brace) = rest.find(['{', '}']) {
        let Some((inside, after)) = rest[brace..]
            .strip_prefix('{')
            .and_then(|open| open.split_once('}'))
        else {
            return false;
        };
        if !inside.trim().strip_prefix('$').is_some_and(is_name) {
            return false;
        }
        rest = after;
    }
    true
}
