//! Checks the release tasks: `changelog-section`, `release-prep` and `release-gates`.

mod support;

use xtask::changelog;

const CHANGELOG: &str = "# Changelog

All notable changes to Dongleless are written here.

## [Unreleased]

### Fixed

- The tray menu opens on the first click.

## [0.6.0] - 2026-12-20

### Added

- Dongleless updates itself from the tray menu.

## [0.5.0] - 2026-11-02

## [0.4.0] - 2026-10-01

- First setup without administrator rights.

[Unreleased]: https://github.com/aeternus-oss/dongleless/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/aeternus-oss/dongleless/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/aeternus-oss/dongleless/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/aeternus-oss/dongleless/releases/tag/v0.4.0
";

#[test]
fn the_section_of_a_version_is_its_text_up_to_the_next_heading() {
    assert_eq!(
        changelog::section(CHANGELOG, "0.6.0").unwrap(),
        "### Added\n\n- Dongleless updates itself from the tray menu."
    );
}

#[test]
fn the_last_section_stops_before_the_compare_links() {
    assert_eq!(
        changelog::section(CHANGELOG, "0.4.0").unwrap(),
        "- First setup without administrator rights."
    );
}

#[test]
fn a_missing_section_is_an_error_naming_the_version() {
    let error = changelog::section(CHANGELOG, "0.7.0").unwrap_err();
    assert!(matches!(error, changelog::Error::MissingSection(ref version) if version == "0.7.0"));
    assert!(error.to_string().contains("0.7.0"), "{error}");
}

#[test]
fn an_empty_section_is_an_error_naming_the_version() {
    let error = changelog::section(CHANGELOG, "0.5.0").unwrap_err();
    assert!(matches!(error, changelog::Error::EmptySection(ref version) if version == "0.5.0"));
    assert!(error.to_string().contains("0.5.0"), "{error}");
}

#[test]
fn unreleased_is_never_a_release_section() {
    for version in ["Unreleased", "unreleased", "0.6", "v0.6.0", "0.6.0-rc.1"] {
        assert!(
            matches!(
                changelog::section(CHANGELOG, version),
                Err(changelog::Error::Version(_))
            ),
            "{version}"
        );
    }
}

#[test]
fn an_undated_heading_is_not_a_release_section() {
    let text = "## [0.6.0]\n\n- Something.\n";
    assert!(matches!(
        changelog::section(text, "0.6.0"),
        Err(changelog::Error::MissingSection(_))
    ));
}

const REPOSITORY_URL: &str = "https://github.com/aeternus-oss/dongleless";

#[test]
fn preparing_moves_unreleased_into_a_dated_section_with_compare_links() {
    let prepared = changelog::prepare(
        CHANGELOG,
        "0.6.1",
        Some("0.6.0"),
        "2027-01-05",
        REPOSITORY_URL,
    )
    .unwrap();
    let expected_top = "## [Unreleased]

## [0.6.1] - 2027-01-05

### Fixed

- The tray menu opens on the first click.

## [0.6.0] - 2026-12-20
";
    assert!(prepared.contains(expected_top), "{prepared}");
    let expected_links =
        "[Unreleased]: https://github.com/aeternus-oss/dongleless/compare/v0.6.1...HEAD
[0.6.1]: https://github.com/aeternus-oss/dongleless/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/aeternus-oss/dongleless/compare/v0.5.0...v0.6.0
";
    assert!(prepared.contains(expected_links), "{prepared}");
    assert_eq!(
        changelog::section(&prepared, "0.6.1").unwrap(),
        "### Fixed\n\n- The tray menu opens on the first click."
    );
    assert_eq!(prepared.matches("[Unreleased]").count(), 2, "{prepared}");
}

#[test]
fn preparing_adds_the_compare_links_when_there_are_none() {
    let text = "# Changelog\n\n## [Unreleased]\n\n- First entry.\n";
    let prepared =
        changelog::prepare(text, "0.6.0", Some("0.5.0"), "2026-12-20", REPOSITORY_URL).unwrap();
    assert_eq!(
        prepared,
        "# Changelog

## [Unreleased]

## [0.6.0] - 2026-12-20

- First entry.

[Unreleased]: https://github.com/aeternus-oss/dongleless/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/aeternus-oss/dongleless/compare/v0.5.0...v0.6.0
"
    );
    let first = changelog::prepare(text, "0.1.0", None, "2026-12-20", REPOSITORY_URL).unwrap();
    assert!(
        first
            .ends_with("[0.1.0]: https://github.com/aeternus-oss/dongleless/releases/tag/v0.1.0\n"),
        "{first}"
    );
}

#[test]
fn preparing_refuses_an_empty_unreleased_section_a_released_version_and_no_unreleased() {
    let prepared = changelog::prepare(
        CHANGELOG,
        "0.6.1",
        Some("0.6.0"),
        "2027-01-05",
        REPOSITORY_URL,
    )
    .unwrap();
    assert_eq!(
        changelog::prepare(
            &prepared,
            "0.6.2",
            Some("0.6.1"),
            "2027-01-06",
            REPOSITORY_URL
        ),
        Err(changelog::Error::EmptyUnreleased)
    );
    assert_eq!(
        changelog::prepare(
            CHANGELOG,
            "0.6.0",
            Some("0.5.0"),
            "2027-01-06",
            REPOSITORY_URL
        ),
        Err(changelog::Error::AlreadyReleased("0.6.0".to_string()))
    );
    assert_eq!(
        changelog::prepare("# Changelog\n", "0.6.0", None, "2027-01-06", REPOSITORY_URL),
        Err(changelog::Error::MissingUnreleased)
    );
    assert_eq!(
        changelog::prepare(CHANGELOG, "0.7", None, "2027-01-06", REPOSITORY_URL),
        Err(changelog::Error::Version("0.7".to_string()))
    );
}

fn xtask_command(arguments: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(arguments)
        .current_dir(support::root())
        .output()
        .unwrap()
}

fn changelog_file(text: &str) -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("CHANGELOG.md");
    std::fs::write(&path, text).unwrap();
    let path = path.to_string_lossy().into_owned();
    (folder, path)
}

#[test]
fn the_changelog_section_task_prints_the_section() {
    let (_folder, path) = changelog_file(CHANGELOG);
    let output = xtask_command(&["changelog-section", "0.6.0", "--changelog", &path]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "### Added\n\n- Dongleless updates itself from the tray menu.\n"
    );
}

#[test]
fn the_changelog_section_task_fails_naming_a_missing_version() {
    let (_folder, path) = changelog_file(CHANGELOG);
    for version in ["0.7.0", "0.5.0"] {
        let output = xtask_command(&["changelog-section", version, "--changelog", &path]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(version), "{stderr}");
    }
}

mod prep {
    use std::path::Path;
    use std::process::Command;

    use xtask::prep;

    const MANIFEST: &str = "[workspace]
members = [\".\", \"xtask\"]

[workspace.package]
edition = \"2024\"

[package]
name = \"Dongleless\"
version = \"0.6.0\"
edition.workspace = true

[dependencies]
windows = { version = \"0.62\" }
";

    const LOCK: &str = "version = 4

[[package]]
name = \"Dongleless\"
version = \"0.6.0\"
dependencies = [
 \"windows\",
]

[[package]]
name = \"windows\"
version = \"0.6.0\"
";

    #[test]
    fn the_manifest_bump_changes_only_the_package_version() {
        let (bumped, previous) = prep::bump_manifest(MANIFEST, "0.6.1").unwrap();
        assert_eq!(previous, "0.6.0");
        assert_eq!(
            bumped,
            MANIFEST.replace("version = \"0.6.0\"", "version = \"0.6.1\"")
        );
    }

    #[test]
    fn the_lock_bump_changes_only_the_programs_entry() {
        let bumped = prep::bump_lock(LOCK, "0.6.1").unwrap();
        assert_eq!(
            bumped,
            LOCK.replacen(
                "name = \"Dongleless\"\nversion = \"0.6.0\"",
                "name = \"Dongleless\"\nversion = \"0.6.1\"",
                1
            )
        );
        assert!(bumped.contains("name = \"windows\"\nversion = \"0.6.0\""));
    }

    #[test]
    fn the_date_is_the_utc_calendar_day() {
        assert_eq!(prep::civil_date(0), "1970-01-01");
        assert_eq!(prep::civil_date(1_709_164_800), "2024-02-29");
        assert_eq!(prep::civil_date(1_797_638_399), "2026-12-18");
    }

    fn git(folder: &Path, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .args(arguments)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn repository() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        git(path, &["init", "--quiet", "--initial-branch=main"]);
        git(path, &["config", "user.name", "Test"]);
        git(path, &["config", "user.email", "test@example.com"]);
        git(path, &["config", "commit.gpgsign", "false"]);
        std::fs::write(path.join("Cargo.toml"), MANIFEST).unwrap();
        std::fs::write(path.join("Cargo.lock"), LOCK).unwrap();
        std::fs::write(path.join("CHANGELOG.md"), super::CHANGELOG).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "start"]);
        folder
    }

    #[test]
    fn release_prep_bumps_the_version_and_dates_the_changelog_in_one_commit() {
        let folder = repository();
        let path = folder.path();
        prep::prepare(path, "0.6.1", "2027-01-05").unwrap();
        assert_eq!(git(path, &["rev-list", "--count", "HEAD"]).trim(), "2");
        assert_eq!(git(path, &["status", "--porcelain"]), "");
        let changed = git(path, &["show", "--name-only", "--format=%s", "HEAD"]);
        assert_eq!(
            changed.trim(),
            "chore: 🔖 release 0.6.1\n\nCHANGELOG.md\nCargo.lock\nCargo.toml"
        );
        let manifest = std::fs::read_to_string(path.join("Cargo.toml")).unwrap();
        assert!(manifest.contains("version = \"0.6.1\""), "{manifest}");
        let changelog = std::fs::read_to_string(path.join("CHANGELOG.md")).unwrap();
        assert!(changelog.contains("## [0.6.1] - 2027-01-05"), "{changelog}");
        assert!(
            changelog.contains(
                "[0.6.1]: https://github.com/aeternus-oss/dongleless/compare/v0.6.0...v0.6.1"
            ),
            "{changelog}"
        );
    }

    #[test]
    fn release_prep_refuses_a_dirty_tree_and_an_older_version_and_writes_nothing() {
        let folder = repository();
        let path = folder.path();
        std::fs::write(path.join("notes.txt"), "work in progress").unwrap();
        let error = prep::prepare(path, "0.6.1", "2027-01-05").unwrap_err();
        assert!(error.to_string().contains("notes.txt"), "{error}");
        std::fs::remove_file(path.join("notes.txt")).unwrap();
        for version in ["0.6.0", "0.5.9"] {
            let error = prep::prepare(path, version, "2027-01-05").unwrap_err();
            assert!(error.to_string().contains("0.6.0"), "{error}");
        }
        assert_eq!(git(path, &["rev-list", "--count", "HEAD"]).trim(), "1");
        assert_eq!(git(path, &["status", "--porcelain"]), "");
    }

    #[test]
    fn release_prep_refuses_an_empty_unreleased_section() {
        let folder = repository();
        let path = folder.path();
        prep::prepare(path, "0.6.1", "2027-01-05").unwrap();
        let error = prep::prepare(path, "0.6.2", "2027-01-06").unwrap_err();
        assert!(error.to_string().contains("[Unreleased]"), "{error}");
        assert_eq!(git(path, &["rev-list", "--count", "HEAD"]).trim(), "2");
    }
}

mod gates {
    use std::cell::RefCell;

    use xtask::gates::{self, Gate, GitHub};

    const REPOSITORY: &str = "aeternus-oss/dongleless";
    const TAG_SHA: &str = "1111111111111111111111111111111111111111";
    const COMMIT: &str = "2222222222222222222222222222222222222222";

    /// Answers `gh api` calls by the endpoint they name, and records every call.
    struct FakeGitHub {
        answers: Vec<(String, Result<String, String>)>,
        calls: RefCell<Vec<String>>,
    }

    impl FakeGitHub {
        fn new() -> Self {
            FakeGitHub {
                answers: Vec::new(),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn answer(mut self, endpoint: &str, answer: &str) -> Self {
            self.answers
                .push((endpoint.to_string(), Ok(answer.to_string())));
            self
        }

        fn fail(mut self, endpoint: &str, error: &str) -> Self {
            self.answers
                .push((endpoint.to_string(), Err(error.to_string())));
            self
        }

        /// An annotated tag signed with a key GitHub verifies, on main, with CI passed.
        fn good_release() -> Self {
            FakeGitHub::new()
                .answer(
                    &format!("repos/{REPOSITORY}/git/ref/tags/v0.6.0"),
                    &format!("tag {TAG_SHA}"),
                )
                .answer(
                    &format!("repos/{REPOSITORY}/git/tags/{TAG_SHA}"),
                    &format!("commit\t{COMMIT}\ttrue\tvalid"),
                )
                .answer(
                    &format!("repos/{REPOSITORY}/compare/{COMMIT}...main"),
                    "identical",
                )
                .answer(
                    &format!("repos/{REPOSITORY}/commits/{COMMIT}/check-runs"),
                    "in_progress\nsuccess",
                )
        }

        fn replace(mut self, endpoint: &str, answer: &str) -> Self {
            self.answers.retain(|(known, _)| known != endpoint);
            self.answer(endpoint, answer)
        }
    }

    impl GitHub for FakeGitHub {
        fn api(&self, arguments: &[&str]) -> Result<String, String> {
            self.calls.borrow_mut().push(arguments.join(" "));
            self.answers
                .iter()
                .find(|(endpoint, _)| arguments.contains(&endpoint.as_str()))
                .map(|(_, answer)| answer.clone())
                .unwrap_or_else(|| Err(format!("no answer for {arguments:?}")))
        }
    }

    fn failed_gates(report: &gates::Report) -> Vec<Gate> {
        report.failed.iter().map(|failure| failure.gate).collect()
    }

    #[test]
    fn a_signed_annotated_tag_on_main_with_ci_passed_and_a_changelog_section_passes() {
        let github = FakeGitHub::good_release();
        let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert!(report.failed.is_empty(), "{report}");
        assert_eq!(
            report.passed,
            vec![
                Gate::TagName,
                Gate::AnnotatedTag,
                Gate::Signature,
                Gate::OnMain,
                Gate::CiPassed,
                Gate::Changelog
            ]
        );
        let calls = github.calls.borrow().join("\n");
        assert!(
            calls.contains("--method GET repos/aeternus-oss/dongleless/commits/2222222222222222222222222222222222222222/check-runs -f check_name=CI passed"),
            "{calls}"
        );
    }

    #[test]
    fn a_lightweight_tag_fails_the_annotated_and_signature_gates_by_name() {
        let github = FakeGitHub::good_release().replace(
            &format!("repos/{REPOSITORY}/git/ref/tags/v0.6.0"),
            &format!("commit {COMMIT}"),
        );
        let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert_eq!(
            failed_gates(&report),
            vec![Gate::AnnotatedTag, Gate::Signature]
        );
        let text = report.to_string();
        assert!(text.contains("annotated tag"), "{text}");
        assert!(text.contains("lightweight"), "{text}");
        assert!(report.passed.contains(&Gate::OnMain), "{report}");
    }

    #[test]
    fn a_tag_github_cannot_verify_fails_the_signature_gate_with_the_reason() {
        let github = FakeGitHub::good_release().replace(
            &format!("repos/{REPOSITORY}/git/tags/{TAG_SHA}"),
            &format!("commit\t{COMMIT}\tfalse\tunknown_key"),
        );
        let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert_eq!(failed_gates(&report), vec![Gate::Signature]);
        assert!(report.to_string().contains("unknown_key"), "{report}");
    }

    #[test]
    fn a_commit_off_main_fails_the_main_gate() {
        let github = FakeGitHub::good_release().replace(
            &format!("repos/{REPOSITORY}/compare/{COMMIT}...main"),
            "diverged",
        );
        let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert_eq!(failed_gates(&report), vec![Gate::OnMain]);
        assert!(report.to_string().contains("diverged"), "{report}");
    }

    #[test]
    fn a_commit_without_a_successful_ci_passed_check_fails_the_ci_gate() {
        for conclusions in ["", "failure", "in_progress\ncancelled"] {
            let github = FakeGitHub::good_release().replace(
                &format!("repos/{REPOSITORY}/commits/{COMMIT}/check-runs"),
                conclusions,
            );
            let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
            assert_eq!(failed_gates(&report), vec![Gate::CiPassed], "{conclusions}");
            assert!(report.to_string().contains("CI passed"), "{report}");
        }
    }

    #[test]
    fn a_tag_without_a_changelog_section_fails_naming_the_version() {
        let github = FakeGitHub::good_release().replace(
            &format!("repos/{REPOSITORY}/git/ref/tags/v0.7.0"),
            &format!("tag {TAG_SHA}"),
        );
        let report = gates::check("v0.7.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert_eq!(failed_gates(&report), vec![Gate::Changelog]);
        assert!(report.to_string().contains("0.7.0"), "{report}");
        let report = gates::check("v0.6.0", REPOSITORY, None, &FakeGitHub::good_release());
        assert_eq!(failed_gates(&report), vec![Gate::Changelog]);
        assert!(report.to_string().contains("CHANGELOG.md"), "{report}");
    }

    #[test]
    fn a_tag_that_is_not_v_and_a_release_version_fails_the_name_gate() {
        let github = FakeGitHub::good_release()
            .replace(
                &format!("repos/{REPOSITORY}/git/ref/tags/0.6.0"),
                &format!("tag {TAG_SHA}"),
            )
            .replace(
                &format!("repos/{REPOSITORY}/git/ref/tags/v0.6.0-rc.1"),
                &format!("tag {TAG_SHA}"),
            );
        for tag in ["0.6.0", "v0.6.0-rc.1"] {
            let report = gates::check(tag, REPOSITORY, Some(super::CHANGELOG), &github);
            assert!(failed_gates(&report).contains(&Gate::TagName), "{report}");
            assert!(failed_gates(&report).contains(&Gate::Changelog), "{report}");
        }
    }

    #[test]
    fn a_tag_github_does_not_know_fails_every_gate_that_needs_it() {
        let github = FakeGitHub::new().fail(
            &format!("repos/{REPOSITORY}/git/ref/tags/v0.6.0"),
            "HTTP 404: Not Found",
        );
        let report = gates::check("v0.6.0", REPOSITORY, Some(super::CHANGELOG), &github);
        assert_eq!(
            failed_gates(&report),
            vec![
                Gate::AnnotatedTag,
                Gate::Signature,
                Gate::OnMain,
                Gate::CiPassed
            ]
        );
        assert!(report.to_string().contains("HTTP 404"), "{report}");
    }

    #[test]
    fn the_task_needs_a_tag() {
        let output = super::xtask_command(&["release-gates"]);
        assert!(!output.status.success());
        assert_eq!(output.status.code(), Some(2));
    }
}

mod smoke {
    use xtask::sign;

    fn signed_setup(version: &str) -> (tempfile::TempDir, std::path::PathBuf, String) {
        let pair = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::SlhDsa)
            .unwrap();
        let secret_key = pair.sk.to_box(None).unwrap().to_string();
        let public_key = pair.pk.to_box().unwrap().to_string();
        let folder = tempfile::tempdir().unwrap();
        let setup = folder
            .path()
            .join(format!("Dongleless-Setup-{version}.exe"));
        std::fs::write(&setup, b"MZ pretend setup").unwrap();
        sign::sign_setup(&setup, version, &secret_key, None, &public_key).unwrap();
        (folder, setup, public_key)
    }

    #[test]
    fn a_published_setup_verifies_against_its_signature_and_version() {
        let (_folder, setup, public_key) = signed_setup("1.2.3");
        sign::verify_setup(&setup, "1.2.3", &public_key).unwrap();
    }

    #[test]
    fn a_changed_setup_or_another_version_fails_verification() {
        let (_folder, setup, public_key) = signed_setup("1.2.3");
        assert!(matches!(
            sign::verify_setup(&setup, "1.2.4", &public_key),
            Err(sign::Error::Verify(_))
        ));
        std::fs::write(&setup, b"MZ changed setup").unwrap();
        assert!(matches!(
            sign::verify_setup(&setup, "1.2.3", &public_key),
            Err(sign::Error::Verify(_))
        ));
    }

    #[test]
    fn the_verify_task_uses_the_programs_key() {
        let (_folder, setup, _public_key) = signed_setup("1.2.3");
        let output = super::xtask_command(&["verify-setup", &setup.to_string_lossy(), "1.2.3"]);
        assert!(!output.status.success(), "a foreign key never verifies");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("does not verify"), "{stderr}");
    }
}
