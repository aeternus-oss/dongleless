//! Compiles every `locales/*/tray.ftl` into static tables, so an unreadable translation
//! fails the build. For Windows targets it also embeds the resources in `assets/`.
//!
//! `tests/texts.rs` includes this file without `main` to test the compiler.

use std::collections::BTreeMap;
#[cfg(not(test))]
use std::error::Error;
use std::fs;
use std::path::Path;

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Message, Pattern, PatternElement};

pub type Messages = BTreeMap<String, String>;
/// The messages of every locale by tag, with English for whatever a locale lacks.
pub type Locales = BTreeMap<String, Messages>;

const FALLBACK: &str = "en";

pub fn compile(folder: &Path) -> Result<Locales, String> {
    let cannot_list = |error| format!("cannot list {}: {error}", folder.display());
    let mut locales = Locales::new();
    for entry in fs::read_dir(folder).map_err(cannot_list)? {
        let entry = entry.map_err(cannot_list)?;
        let path = entry.path().join("tray.ftl");
        if !path.is_file() {
            continue;
        }
        let tag = entry
            .file_name()
            .into_string()
            .map_err(|name| format!("not a language tag: {name:?}"))?;
        let messages = read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        locales.insert(tag, messages);
    }
    let english = locales
        .get(FALLBACK)
        .cloned()
        .ok_or_else(|| format!("{} has no {FALLBACK}/tray.ftl", folder.display()))?;
    for messages in locales.values_mut() {
        for (key, value) in &english {
            messages.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    Ok(locales)
}

/// The messages of one file. Only text and `{ $name }` can be shown, so anything else
/// Fluent allows is an error too.
fn read(path: &Path) -> Result<Messages, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let resource = fluent_syntax::parser::parse(text.trim_start_matches('\u{feff}'))
        .map_err(|(_, errors)| format!("syntax error: {errors:?}"))?;
    let mut messages = Messages::new();
    for entry in resource.body {
        match entry {
            Entry::Message(Message {
                id,
                value: Some(pattern),
                attributes,
                ..
            }) if attributes.is_empty() => {
                let value = render(&pattern)
                    .ok_or_else(|| format!("message {} is more than text", id.name))?;
                if messages.insert(id.name.to_owned(), value).is_some() {
                    return Err(format!("message {} is written twice", id.name));
                }
            }
            Entry::Comment(_) | Entry::GroupComment(_) | Entry::ResourceComment(_) => {}
            other => return Err(format!("not a plain message: {other:?}")),
        }
    }
    Ok(messages)
}

fn render(pattern: &Pattern<&str>) -> Option<String> {
    pattern
        .elements
        .iter()
        .map(|element| match element {
            PatternElement::TextElement { value } => Some((*value).to_owned()),
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::VariableReference { id }),
            } => Some(format!("{{ ${} }}", id.name)),
            PatternElement::Placeable { .. } => None,
        })
        .collect()
}

#[cfg(not(test))]
fn table(locales: &Locales) -> String {
    let mut table = String::from("const LOCALES: &[(&str, &[(&str, &str)])] = &[\n");
    for (tag, messages) in locales {
        table.push_str(&format!("    ({tag:?}, &[\n"));
        for (key, value) in messages {
            table.push_str(&format!("        ({key:?}, {value:?}),\n"));
        }
        table.push_str("    ]),\n");
    }
    table.push_str("];\n");
    table
}

#[cfg(not(test))]
fn main() -> Result<(), Box<dyn Error>> {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let locales = root.join("locales");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", locales.display());

    let out = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    fs::write(out.join("locales.rs"), table(&compile(&locales)?))?;
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        embed_resources(&root, &out)?;
    }
    Ok(())
}

/// Links the icon, the manifest and the version information into `Dongleless.exe`.
#[cfg(not(test))]
fn embed_resources(root: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let assets = root.join("assets");
    println!("cargo:rerun-if-changed={}", assets.display());

    let part = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}"));
    let header = format!(
        "#define VERSION_NUMBERS {},{},{},0\n#define VERSION_TEXT \"{}\"\n",
        part("MAJOR")?,
        part("MINOR")?,
        part("PATCH")?,
        std::env::var("CARGO_PKG_VERSION")?
    );
    fs::write(out.join("version.h"), header)?;

    let compiled = embed_resource::compile(
        assets.join("dongleless.rc"),
        embed_resource::ParamsIncludeDirs([out]),
    );
    // A release is built on Windows and must have its resources. Elsewhere a cross check
    // runs without a resource compiler.
    if cfg!(windows) {
        compiled.manifest_required()?;
    } else {
        compiled.manifest_optional()?;
    }
    Ok(())
}
