//! Checks the multi-file winget manifest template in `winget/` and the runbook of its first,
//! manual submission in `docs/winget.md`.

mod support;

use support::{collapse_whitespace, read, root};

const PACKAGE: &str = "Aeternus.Dongleless";

fn manifest_files() -> [String; 3] {
    [
        format!("winget/{PACKAGE}.yaml"),
        format!("winget/{PACKAGE}.installer.yaml"),
        format!("winget/{PACKAGE}.locale.en-US.yaml"),
    ]
}

/// The value of the first top-level or list-item `key: value` line, without quotes.
fn value(manifest: &str, key: &str) -> String {
    manifest
        .lines()
        .map(|line| line.trim_start().trim_start_matches("- "))
        .find_map(|line| line.strip_prefix(&format!("{key}: ")))
        .map(|found| found.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| panic!("{key} is missing from {manifest}"))
}

/// The `AppId` of the Inno Setup script, without the doubled brace that escapes it.
fn inno_app_id() -> String {
    let script = read("installer/dongleless.iss");
    let id = script
        .lines()
        .find_map(|line| line.strip_prefix("AppId="))
        .expect("the setup has an AppId");
    id.trim().replacen("{{", "{", 1)
}

#[test]
fn the_template_is_multi_file_with_one_version_and_schema() {
    let version = value(&read(&format!("winget/{PACKAGE}.yaml")), "PackageVersion");
    let schema_version = value(&read(&format!("winget/{PACKAGE}.yaml")), "ManifestVersion");
    for (file, manifest_type) in
        manifest_files()
            .iter()
            .zip(["version", "installer", "defaultLocale"])
    {
        let manifest = read(file);
        assert_eq!(value(&manifest, "PackageIdentifier"), PACKAGE, "{file}");
        assert_eq!(value(&manifest, "PackageVersion"), version, "{file}");
        assert_eq!(value(&manifest, "ManifestType"), manifest_type, "{file}");
        assert_eq!(
            value(&manifest, "ManifestVersion"),
            schema_version,
            "{file}"
        );
        let schema = format!(
            "# yaml-language-server: $schema=https://aka.ms/winget-manifest.{manifest_type}.{schema_version}.schema.json"
        );
        assert!(
            manifest.starts_with(&schema),
            "{file} does not start with {schema}"
        );
    }
    let version_manifest = read(&format!("winget/{PACKAGE}.yaml"));
    assert_eq!(value(&version_manifest, "DefaultLocale"), "en-US");
    let folder = std::fs::read_dir(root().join("winget")).expect("winget/ exists");
    assert_eq!(
        folder.count(),
        3,
        "winget/ holds exactly the three manifests"
    );
}

#[test]
fn the_template_version_is_the_crate_version() {
    let cargo = read("Cargo.toml");
    let crate_version = cargo
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .map(|found| found.trim_matches('"').to_string())
        .expect("Cargo.toml has a version");
    let version = value(&read(&format!("winget/{PACKAGE}.yaml")), "PackageVersion");
    assert_eq!(version, crate_version);
}

#[test]
fn the_installer_is_the_per_user_inno_setup_from_the_release() {
    let installer = read(&format!("winget/{PACKAGE}.installer.yaml"));
    let version = value(&installer, "PackageVersion");
    assert_eq!(value(&installer, "InstallerType"), "inno");
    assert_eq!(value(&installer, "Scope"), "user");
    assert_eq!(value(&installer, "Architecture"), "x64");
    assert_eq!(
        value(&installer, "InstallerUrl"),
        format!(
            "https://github.com/aeternus-oss/dongleless/releases/download/v{version}/Dongleless-Setup-{version}.exe"
        )
    );
    assert_eq!(
        value(&installer, "ProductCode"),
        format!("{}_is1", inno_app_id())
    );
    assert!(installer.contains("InstallerSha256: "), "{installer}");
}

#[test]
fn the_locale_describes_the_program_neutrally() {
    let locale = read(&format!("winget/{PACKAGE}.locale.en-US.yaml"));
    assert_eq!(value(&locale, "PackageLocale"), "en-US");
    assert_eq!(value(&locale, "PackageName"), "Dongleless");
    assert_eq!(value(&locale, "Publisher"), "Dongleless contributors");
    assert_eq!(
        value(&locale, "ShortDescription"),
        "Lovense Connect without a dongle"
    );
    assert_eq!(value(&locale, "License"), "MIT");
    assert_eq!(
        value(&locale, "PackageUrl"),
        "https://github.com/aeternus-oss/dongleless"
    );
}

#[test]
fn no_manifest_has_sexual_wording() {
    for file in manifest_files() {
        let lowered = read(&file).to_lowercase();
        for word in [
            "sex", "adult", "toy", "vibrat", "nsfw", "erotic", "porn", "intimate", "pleasure",
        ] {
            assert!(!lowered.contains(word), "{word} is in {file}");
        }
    }
}

#[test]
fn the_runbook_covers_the_first_submission_and_its_risks() {
    let runbook = collapse_whitespace(&read("docs/winget.md"));
    for wanted in [
        "classic",
        "`public_repo`",
        "fork",
        "microsoft/winget-pkgs",
        "komac submit",
        ".github/winget-manifest.sh",
        "Inno Setup 7.1",
        "0.5.0 or later",
        "per machine",
        "`WINGET_TOKEN`",
        "gh secret set WINGET_TOKEN",
        "moderat",
        "third-party name",
        "unsigned",
        "debugging port",
        "silent install",
        "desktop",
        "start with Windows",
        "UAC",
        "data folder",
    ] {
        assert!(
            runbook.contains(wanted),
            "{wanted} is missing from docs/winget.md"
        );
    }
}

/// Runs the script that writes the manifests of a release, with a checksum file made here.
#[cfg(unix)]
#[test]
fn the_release_manifests_take_the_version_and_the_checksum() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let sums = folder.path().join("SHA256SUMS");
    let hash = "ab".repeat(32);
    std::fs::write(&sums, format!("{hash}  Dongleless-Setup-9.8.7.exe\n")).expect("written");
    let output = folder.path().join("manifests");
    let run = |version: &str| {
        std::process::Command::new("bash")
            .arg(root().join(".github/winget-manifest.sh"))
            .args([version.as_ref(), sums.as_os_str(), output.as_os_str()])
            .status()
            .expect("bash runs")
    };

    assert!(!run("1.0.0").success(), "a release without a checksum");
    assert!(run("9.8.7").success());

    for file in manifest_files() {
        let name = file.trim_start_matches("winget/");
        let manifest = std::fs::read_to_string(output.join(name)).expect("written");
        assert_eq!(value(&manifest, "PackageVersion"), "9.8.7", "{name}");
        assert!(!manifest.contains("Template of"), "{manifest}");
        if name.ends_with(".installer.yaml") {
            assert_eq!(value(&manifest, "InstallerSha256"), hash.to_uppercase());
            assert!(manifest.contains("/v9.8.7/Dongleless-Setup-9.8.7.exe"));
        }
    }
}
