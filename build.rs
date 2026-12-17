//! Embeds every `locales/*/tray.ftl` into the binary.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let locales = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("locales");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", locales.display());

    let mut tags = Vec::new();
    for entry in fs::read_dir(&locales)? {
        let entry = entry?;
        if entry.path().join("tray.ftl").is_file() {
            let tag = entry.file_name().into_string();
            tags.push(tag.map_err(|name| format!("not a language tag: {name:?}"))?);
        }
    }
    tags.sort();

    let mut table = String::from("const LOCALES: &[(&str, &str)] = &[\n");
    for tag in tags {
        let path = locales.join(&tag).join("tray.ftl");
        let path = path.to_str().ok_or("the locales path is not UTF-8")?;
        table.push_str(&format!("    ({tag:?}, include_str!({path:?})),\n"));
    }
    table.push_str("];\n");

    let out = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(out.join("locales.rs"), table)?;
    Ok(())
}
