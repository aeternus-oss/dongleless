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
fn the_version_has_its_changelog_section() {
    let manifest = read("Cargo.toml");
    let package = manifest
        .split("\n[")
        .find(|section| section.starts_with("[package]") || section.starts_with("package]"))
        .expect("Cargo.toml has a [package] table");
    let version = package
        .lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .expect("the package has a version");
    xtask::changelog::section(&read("CHANGELOG.md"), version)
        .unwrap_or_else(|error| panic!("{error}"));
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

const GUIDES: [&str; 2] = ["docs/user-guide.md", "docs/user-guide.es.md"];

fn text_outside_upgrade_note(text: &str, heading: &str) -> String {
    let marker = format!("### {heading}");
    let (before, rest) = text.split_once(&marker).unwrap_or((text, ""));
    let after = rest.split_once("\n## ").map_or("", |(_, after)| after);
    format!("{before}{after}")
}

#[test]
fn guides_mention_com0com_only_in_the_upgrade_note_and_name_inspect_connect() {
    for (name, heading) in [
        (GUIDES[0], "Upgrading from 0.2"),
        (GUIDES[1], "Actualizar desde 0.2"),
    ] {
        let text = read(name);
        assert!(text.contains(&format!("### {heading}")), "{name}");
        assert!(
            !text_outside_upgrade_note(&text, heading)
                .to_lowercase()
                .contains("com0com"),
            "{name}"
        );
        assert!(text.contains("inspect-connect"), "{name}");
    }
}

#[test]
fn guides_say_the_setup_removes_0_4_or_earlier_first() {
    for (name, heading, uninstall) in [
        (
            GUIDES[0],
            "Upgrading from 0.4 or earlier",
            "it runs its uninstaller first",
        ),
        (
            GUIDES[1],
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
fn guides_describe_the_inno_setup_wizard_updates_and_smartscreen_without_velopack() {
    for name in GUIDES {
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
fn fluent_langneg_is_no_direct_dependency() {
    let dependencies = program_dependencies(&read("Cargo.toml"));
    assert!(!dependencies.iter().any(|name| name == "fluent-langneg"));
}

#[test]
fn the_windows_release_target_links_the_c_runtime_statically() {
    let config = read(".cargo/config.toml");
    let (_, section) = config
        .split_once("[target.x86_64-pc-windows-msvc]")
        .expect("the release target has its own settings");
    let section = section.split("\n[").next().unwrap();
    assert!(section.contains("rustflags = [\"-C\", \"target-feature=+crt-static\"]"));
}

#[test]
fn the_program_embeds_its_icon_manifest_and_version() {
    let resources = read("assets/dongleless.rc");
    for wanted in [
        "1 ICON \"dongleless.ico\"",
        "1 24 \"dongleless.manifest\"",
        "VERSIONINFO",
        "VALUE \"ProductName\", \"Dongleless\"",
        "VALUE \"FileDescription\", \"Dongleless\"",
        "VALUE \"FileVersion\", VERSION_TEXT",
        "VALUE \"ProductVersion\", VERSION_TEXT",
    ] {
        assert!(resources.contains(wanted), "{wanted}");
    }
}

#[test]
fn the_manifest_declares_what_the_program_needs_from_windows() {
    let manifest = collapse_whitespace(&read("assets/dongleless.manifest"));
    for wanted in [
        ">PerMonitorV2<",
        "level=\"asInvoker\"",
        "name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"",
        "<supportedOS Id=\"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}\"/>",
        ">UTF-8<",
        ">true</longPathAware>",
    ] {
        assert!(manifest.contains(wanted), "{wanted}");
    }
}

#[test]
fn the_icon_holds_every_size_from_16_to_256_pixels() {
    let icon = std::fs::read(support::root().join("assets/dongleless.ico")).expect("the icon");
    let count = usize::from(u16::from_le_bytes([icon[4], icon[5]]));
    let sizes: Vec<u32> = (0..count)
        .map(|index| match icon[6 + index * 16] {
            0 => 256,
            side => u32::from(side),
        })
        .collect();
    assert_eq!(sizes, [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]);
}

#[test]
fn readmes_state_their_version_link_the_privacy_policy_and_need_no_hash_check_to_install() {
    for (name, install, version) in [
        ("README.md", "## Install\n", "describe version 0.6.0."),
        (
            "README.es.md",
            "## Instalación\n",
            "describen la versión 0.6.0.",
        ),
    ] {
        let text = read(name);
        assert!(text.contains(version), "{name}: {version}");
        assert!(text.contains("](PRIVACY_POLICY.md)"), "{name}");
        assert!(text.contains("SmartScreen"), "{name}");
        let (_, steps) = text
            .split_once(install)
            .unwrap_or_else(|| panic!("{name} has no install section"));
        let steps = steps.split("\n#").next().unwrap();
        assert!(!steps.contains("SHA256SUMS"), "{name}: {steps}");
        for link in steps.split("](#").skip(1) {
            let anchor = link.split(')').next().unwrap();
            assert!(
                text.lines().any(|line| heading_anchor(line) == anchor),
                "{name}: #{anchor}"
            );
        }
    }
}

fn heading_anchor(line: &str) -> String {
    line.trim_start_matches('#')
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}
