//! Checks the pinned toolchain, the edition, the shared lints and the removed leftovers.

mod support;

use support::{read, root};

/// The lines of the `[name]` table of a TOML file, without the header.
fn table<'text>(manifest: &'text str, name: &str) -> Vec<&'text str> {
    let header = format!("[{name}]");
    manifest
        .lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn the_toolchain_is_pinned_to_an_exact_stable_version_with_the_windows_target() {
    let toolchain = read("rust-toolchain.toml");
    let lines = table(&toolchain, "toolchain");
    let channel = lines
        .iter()
        .find_map(|line| line.strip_prefix("channel = "))
        .expect("rust-toolchain.toml sets a channel")
        .trim_matches('"');
    let parts: Vec<&str> = channel.split('.').collect();
    assert_eq!(parts.len(), 3, "{channel} is not an exact version");
    assert!(
        parts.iter().all(|part| part.parse::<u32>().is_ok()),
        "{channel}"
    );
    assert!(lines.contains(&r#"components = ["clippy", "rustfmt"]"#));
    assert!(lines.contains(&r#"targets = ["x86_64-pc-windows-msvc"]"#));
}

#[test]
fn the_workspace_declares_edition_2024_and_the_toolchain_version() {
    let manifest = read("Cargo.toml");
    let package = table(&manifest, "workspace.package");
    assert!(package.contains(&r#"edition = "2024""#));
    let toolchain = read("rust-toolchain.toml");
    let channel = table(&toolchain, "toolchain")
        .into_iter()
        .find_map(|line| line.strip_prefix("channel = "))
        .expect("rust-toolchain.toml sets a channel")
        .trim_matches('"')
        .to_string();
    let rust_version = package
        .iter()
        .find_map(|line| line.strip_prefix("rust-version = "))
        .expect("the workspace declares rust-version")
        .trim_matches('"');
    assert!(
        channel.starts_with(rust_version),
        "{rust_version} vs {channel}"
    );
}

#[test]
fn the_workspace_denies_undocumented_and_implicit_unsafe() {
    let manifest = read("Cargo.toml");
    assert!(
        table(&manifest, "workspace.lints.rust").contains(&r#"unsafe_op_in_unsafe_fn = "deny""#)
    );
    assert!(
        table(&manifest, "workspace.lints.clippy")
            .contains(&r#"undocumented_unsafe_blocks = "deny""#)
    );
}

#[test]
fn every_crate_inherits_the_edition_and_the_lints() {
    for path in ["Cargo.toml", "xtask/Cargo.toml"] {
        let manifest = read(path);
        let package = table(&manifest, "package");
        assert!(package.contains(&"edition.workspace = true"), "{path}");
        assert!(package.contains(&"rust-version.workspace = true"), "{path}");
        assert_eq!(table(&manifest, "lints"), ["workspace = true"], "{path}");
    }
}

#[test]
fn the_recreate_tool_and_the_registry_writer_are_gone() {
    for path in [
        "xtask/src/recreate.rs",
        "xtask/tests/recreate.rs",
        "docs/recreate.md",
        "src/win32/registry.rs",
    ] {
        assert!(!root().join(path).exists(), "{path} still exists");
    }
    assert!(!read("xtask/src/main.rs").contains("recreate"));
    assert!(!read("Cargo.toml").contains("Win32_System_Registry"));
}

#[test]
fn local_python_and_installer_output_is_ignored() {
    let ignore = read(".gitignore");
    let lines: Vec<&str> = ignore.lines().map(str::trim).collect();
    for entry in [
        "__pycache__/",
        "*.pyc",
        ".pytest_cache/",
        ".ruff_cache/",
        "dist/",
        "/dongleless/",
    ] {
        assert!(lines.contains(&entry), "{entry} is not ignored");
    }
}
