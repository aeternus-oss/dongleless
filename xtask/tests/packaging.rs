//! Checks that the program has only its declared crates as dependencies and UPX stays off.

mod support;

use support::{collapse_whitespace, read, workflow};

const REMOVED_LIBRARIES: [&str; 4] = ["pystray", "pillow", "psutil", "pyserial"];
/// Every crate the program may depend on at run time, Windows-only ones included.
const PROGRAM_CRATES: [&str; 7] = [
    "log",
    "minisign-verify",
    "semver",
    "serde_json",
    "tungstenite",
    "ureq",
    "windows-sys",
];

/// The crate names declared in every `[...dependencies]` table of the root manifest,
/// development dependencies excluded.
fn program_dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_dependencies = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_dependencies = trimmed.ends_with(".dependencies]") || trimmed == "[dependencies]";
            continue;
        }
        if !in_dependencies || line.starts_with(char::is_whitespace) || trimmed.starts_with('#') {
            continue;
        }
        if let Some((name, _)) = trimmed.split_once('=') {
            names.push(name.trim().to_string());
        }
    }
    names
}

#[test]
fn the_program_depends_only_on_its_declared_crates() {
    let dependencies = program_dependencies(&read("Cargo.toml"));
    assert!(!dependencies.is_empty());
    for name in &dependencies {
        assert!(PROGRAM_CRATES.contains(&name.as_str()), "{name}");
    }
}

#[test]
fn program_dependencies_skip_development_crates_and_nested_lines() {
    let manifest = "[package]\nname = \"x\"\n\n[dependencies]\nlog = \"0.4\"\n\n\
                    [target.'cfg(windows)'.dependencies]\nwindows-sys = { version = \"1\", features = [\n    \"A\",\n] }\n\n\
                    [dev-dependencies]\ntempfile = \"3\"\n";
    assert_eq!(program_dependencies(manifest), ["log", "windows-sys"]);
}

#[test]
fn the_version_is_0_5_0() {
    let manifest = read("Cargo.toml");
    let package = manifest
        .split("\n[")
        .find(|section| section.starts_with("[package]") || section.starts_with("package]"))
        .expect("Cargo.toml has a [package] table");
    assert!(package.lines().any(|line| line == "version = \"0.5.0\""));
}

#[test]
fn cargo_lock_is_committed() {
    assert!(support::root().join("Cargo.lock").is_file());
}

#[test]
fn build_environment_installs_no_python() {
    let workflow = workflow();
    assert!(!workflow.contains("uv pip install"));
    assert!(!workflow.contains("astral-sh/setup-uv"));
    assert!(!workflow.to_lowercase().contains("pyinstaller"));
}

#[test]
fn removed_libraries_are_not_shipped_or_declared() {
    let shipped = [
        "Cargo.toml",
        ".github/workflows/build.yml",
        "THIRD_PARTY_NOTICES.md",
    ];
    for name in shipped {
        let text = read(name).to_lowercase();
        for library in REMOVED_LIBRARIES {
            assert!(!text.contains(library), "{library} is named in {name}");
        }
    }
}

#[test]
fn the_build_never_packs_with_upx() {
    assert!(!workflow().to_lowercase().contains("upx"));
    assert!(
        !collapse_whitespace(&read("Cargo.toml"))
            .to_lowercase()
            .contains("upx")
    );
}

fn readme_outside_upgrade_note(text: &str, heading: &str) -> String {
    let marker = format!("### {heading}");
    let (before, rest) = text.split_once(&marker).unwrap_or((text, ""));
    let after = rest.split_once("\n## ").map_or("", |(_, after)| after);
    format!("{before}{after}")
}

#[test]
fn readmes_mention_com0com_only_in_the_upgrade_note_and_name_inspect_connect() {
    for (name, heading) in [
        ("README.md", "Upgrading from 0.2"),
        ("README.es.md", "Actualizar desde 0.2"),
    ] {
        let text = read(name);
        assert!(text.contains(&format!("### {heading}")), "{name}");
        assert!(
            !readme_outside_upgrade_note(&text, heading)
                .to_lowercase()
                .contains("com0com"),
            "{name}"
        );
        assert!(text.contains("inspect-connect"), "{name}");
    }
}

#[test]
fn readmes_say_the_setup_removes_0_4_or_earlier_first() {
    for (name, heading, uninstall) in [
        (
            "README.md",
            "Upgrading from 0.4 or earlier",
            "it runs its uninstaller first",
        ),
        (
            "README.es.md",
            "Actualizar desde 0.4 o anterior",
            "ejecuta primero su desinstalador",
        ),
    ] {
        let text = read(name);
        let (_, note) = text
            .split_once(&format!("### {heading}\n"))
            .unwrap_or_else(|| panic!("{name} has no {heading} note"));
        let note = note.split("\n#").next().unwrap();
        assert!(note.contains(uninstall), "{name}");
        assert!(note.contains("C:\\Program Files\\Dongleless"), "{name}");
    }
}

#[test]
fn readmes_describe_the_inno_setup_wizard_updates_and_smartscreen_without_velopack() {
    for name in ["README.md", "README.es.md"] {
        let text = read(name);
        for wanted in [
            "Dongleless-Setup-<",
            ".exe.minisig",
            "%LOCALAPPDATA%\\Programs\\Dongleless",
            "%LOCALAPPDATA%\\Dongleless",
            "SmartScreen",
            "Inno Setup",
            "minisign",
            "--quit",
        ] {
            assert!(text.contains(wanted), "{name}: {wanted}");
        }
        let lowered = text.to_lowercase();
        for stale in [
            "velopack",
            "vpk",
            "win-setup",
            "releases.win.json",
            "\\current\\",
        ] {
            assert!(!lowered.contains(stale), "{name}: {stale}");
        }
    }
}

#[test]
fn readmes_open_by_linking_each_other() {
    let english = read("README.md");
    let spanish = read("README.es.md");
    assert!(english.lines().next().unwrap().contains("(README.es.md)"));
    assert!(spanish.lines().next().unwrap().contains("(README.md)"));
}

fn python_files(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    let entries = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", folder.display()));
    for entry in entries {
        let path = entry.expect("readable folder entry").path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() {
            if !name.starts_with('.') && name != "target" {
                python_files(&path, found);
            }
        } else if name.ends_with(".py") || name == "pyproject.toml" {
            found.push(path);
        }
    }
}

#[test]
fn no_python_file_or_project_remains() {
    let mut found = Vec::new();
    python_files(&support::root(), &mut found);
    python_files(&support::root().join(".github"), &mut found);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn fluent_langneg_is_not_a_direct_dependency() {
    let manifest = read("Cargo.toml");
    assert!(
        !program_dependencies(&manifest).contains(&"fluent-langneg".to_owned()),
        "Cargo.toml still declares fluent-langneg"
    );
    assert!(
        !read("THIRD_PARTY_NOTICES.md").contains("| fluent-langneg | 0.14.2 |"),
        "THIRD_PARTY_NOTICES.md still lists fluent-langneg 0.14.2"
    );
}

#[test]
fn the_toolchain_is_pinned_with_clippy_rustfmt_and_the_windows_target() {
    let toolchain = read("rust-toolchain.toml");
    let channel = toolchain
        .lines()
        .find_map(|line| line.strip_prefix("channel = "))
        .expect("rust-toolchain.toml has no channel")
        .trim_matches('"');
    assert_eq!(
        channel.split('.').count(),
        3,
        "{channel} is not an exact version"
    );
    for needed in ["\"clippy\"", "\"rustfmt\"", "\"x86_64-pc-windows-msvc\""] {
        assert!(
            toolchain.contains(needed),
            "rust-toolchain.toml lacks {needed}"
        );
    }
    let manifest = read("Cargo.toml");
    assert!(manifest.contains(&format!("rust-version = \"{channel}\"")));
}

#[test]
fn both_crates_use_edition_2024_and_the_workspace_lints() {
    let workspace = collapse_whitespace(&read("Cargo.toml"));
    assert!(workspace.contains("[workspace.package] edition = \"2024\""));
    assert!(workspace.contains("unsafe_op_in_unsafe_fn = \"deny\""));
    assert!(workspace.contains("undocumented_unsafe_blocks = \"deny\""));
    for manifest in ["Cargo.toml", "xtask/Cargo.toml"] {
        let text = collapse_whitespace(&read(manifest));
        assert!(text.contains("edition.workspace = true"), "{manifest}");
        assert!(text.contains("[lints] workspace = true"), "{manifest}");
    }
}

#[test]
fn local_python_and_setup_output_is_ignored() {
    let ignored = read(".gitignore");
    for pattern in [
        "__pycache__/",
        "*.pyc",
        ".pytest_cache/",
        ".ruff_cache/",
        "dist/",
        "/dongleless/",
    ] {
        assert!(
            ignored.lines().any(|line| line.trim() == pattern),
            ".gitignore lacks {pattern}"
        );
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
        assert!(!support::root().join(path).exists(), "{path} still exists");
    }
    assert!(!read("Cargo.toml").contains("Win32_System_Registry"));
}

#[test]
fn the_windows_program_links_the_c_runtime_statically() {
    let config = collapse_whitespace(&read(".cargo/config.toml"));
    assert!(config.contains(
        "[target.x86_64-pc-windows-msvc] rustflags = [\"-C\", \"target-feature=+crt-static\"]"
    ));
}

#[test]
fn the_icon_holds_every_size_from_16_to_256_pixels() {
    let icon = std::fs::read(support::root().join("assets/dongleless.ico")).expect("the icon");
    assert_eq!(icon[..4], [0, 0, 1, 0], "not an icon file");
    let count = usize::from(u16::from_le_bytes([icon[4], icon[5]]));
    let sizes: Vec<u32> = (0..count)
        .map(|entry| match icon[6 + 16 * entry] {
            0 => 256,
            width => u32::from(width),
        })
        .collect();
    assert_eq!(sizes, [16, 20, 24, 32, 40, 48, 64, 128, 256]);
}

#[test]
fn the_manifest_declares_what_windows_needs() {
    let manifest = read("assets/dongleless.manifest");
    for wanted in [
        ">PerMonitorV2<",
        "level=\"asInvoker\"",
        "name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"",
        "{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}",
        ">UTF-8</activeCodePage>",
        ">true</longPathAware>",
    ] {
        assert!(manifest.contains(wanted), "{wanted}");
    }
}

#[test]
fn the_resources_name_dongleless_and_take_the_version_from_the_build() {
    let script = read("assets/dongleless.rc");
    for wanted in [
        "1 ICON \"dongleless.ico\"",
        "1 24 \"dongleless.manifest\"",
        "VALUE \"ProductName\", \"Dongleless\"",
        "VALUE \"FileDescription\", \"Dongleless\"",
        "FILEVERSION VERSION_NUMBERS",
        "VALUE \"ProductVersion\", VERSION_TEXT",
    ] {
        assert!(script.contains(wanted), "{wanted}");
    }
}
