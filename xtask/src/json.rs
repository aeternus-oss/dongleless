//! A reader for the small JSON files of this repository, so `xtask` needs no JSON crate.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Chars;

/// Every string, number and boolean of the JSON `text`, keyed by its dotted path
/// (`a.b`, and `a.0` for array items).
pub fn flatten(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    let mut characters = text.chars().peekable();
    value(&mut characters, "", &mut values)?;
    match next_token(&mut characters) {
        None => Ok(values),
        Some(extra) => Err(format!("unexpected {extra:?} after the JSON value")),
    }
}

fn next_token(characters: &mut Peekable<Chars>) -> Option<char> {
    while characters.next_if(|c| c.is_whitespace()).is_some() {}
    characters.next()
}

fn value(
    characters: &mut Peekable<Chars>,
    path: &str,
    values: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    match next_token(characters) {
        Some(open @ ('{' | '[')) => container(characters, open, path, values),
        Some('"') => {
            let text = string(characters)?;
            values.insert(path.to_string(), text);
            Ok(())
        }
        Some(first) if first.is_ascii_alphanumeric() || first == '-' => {
            let mut word = first.to_string();
            while let Some(c) =
                characters.next_if(|c| c.is_ascii_alphanumeric() || "+-.".contains(*c))
            {
                word.push(c);
            }
            values.insert(path.to_string(), word);
            Ok(())
        }
        other => Err(format!(
            "expected a JSON value at {path:?}, found {other:?}"
        )),
    }
}

fn container(
    characters: &mut Peekable<Chars>,
    open: char,
    path: &str,
    values: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let close = if open == '{' { '}' } else { ']' };
    while characters.next_if(|c| c.is_whitespace()).is_some() {}
    if characters.next_if_eq(&close).is_some() {
        return Ok(());
    }
    for index in 0.. {
        let key = if open == '[' {
            index.to_string()
        } else {
            if next_token(characters) != Some('"') {
                return Err(format!("expected a key in {path:?}"));
            }
            let key = string(characters)?;
            if next_token(characters) != Some(':') {
                return Err(format!("expected \":\" after {key:?}"));
            }
            key
        };
        let child = if path.is_empty() {
            key
        } else {
            format!("{path}.{key}")
        };
        value(characters, &child, values)?;
        match next_token(characters) {
            Some(',') => {}
            Some(end) if end == close => break,
            other => return Err(format!("expected \",\" or {close:?}, found {other:?}")),
        }
    }
    Ok(())
}

/// The rest of a string whose opening quote is already read.
fn string(characters: &mut Peekable<Chars>) -> Result<String, String> {
    let mut text = String::new();
    loop {
        match characters.next() {
            Some('"') => return Ok(text),
            Some('\\') => match characters.next() {
                Some(c @ ('"' | '\\' | '/')) => text.push(c),
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                other => return Err(format!("unsupported escape {other:?}")),
            },
            Some(c) => text.push(c),
            None => return Err("unterminated string".to_string()),
        }
    }
}
