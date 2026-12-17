//! Compiles every `locales/*/tray.ftl` into the binary and, for Windows, adds the
//! icon, application manifest and version information in `assets/`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "assets/ftl.rs"]
mod ftl;

const RESOURCES: [&str; 3] = ["dongleless.rc", "dongleless.ico", "dongleless.manifest"];

fn main() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(env::var("OUT_DIR")?);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/ftl.rs");
    write_locales(&root.join("locales"), &out)?;
    if env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        compile_resources(&root.join("assets"), &out)?;
    }
    Ok(())
}

fn write_locales(locales: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", locales.display());
    let mut table = String::from("const LOCALES: &[(&str, &[(&str, &str)])] = &[\n");
    for (tag, messages) in ftl::locales(locales)? {
        table.push_str(&format!("    ({tag:?}, &{messages:?}),\n"));
    }
    table.push_str("];\n");
    fs::write(out.join("locales.rs"), table)?;
    Ok(())
}

/// A Windows host must compile the resources. Elsewhere, where a cross check may
/// have no resource compiler, they are left out with a warning.
fn compile_resources(assets: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    for name in RESOURCES {
        println!("cargo:rerun-if-changed={}", assets.join(name).display());
    }
    let number = |part: &str| env::var(format!("CARGO_PKG_VERSION_{part}"));
    let (major, minor, patch) = (number("MAJOR")?, number("MINOR")?, number("PATCH")?);
    let version = env::var("CARGO_PKG_VERSION")?;
    fs::write(
        out.join("version.rh"),
        format!(
            "#define VERSION_NUMBERS {major},{minor},{patch},0\n#define VERSION_TEXT \"{version}\"\n"
        ),
    )?;
    let parameters = embed_resource::ParamsIncludeDirs([out]);
    let result = embed_resource::compile(assets.join("dongleless.rc"), parameters);
    if cfg!(windows) {
        result.manifest_required()?;
    } else {
        if let embed_resource::CompilationResult::NotAttempted(reason) = &result {
            println!("cargo:warning=Windows resources left out: {reason}");
        }
        result.manifest_optional()?;
    }
    Ok(())
}
