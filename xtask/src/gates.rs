//! `release-gates`: the checks a `v*` tag passes before anything is signed or published. The
//! tag is annotated and signed with a key GitHub verifies for its tagger, its commit is on
//! `main`, that commit has a green `CI passed` check, and `CHANGELOG.md` has its section.

use std::fmt;
use std::process::Command;

use crate::changelog;

/// The check that sums up every CI job of a commit.
pub const CI_CHECK: &str = "CI passed";

/// Reads the GitHub REST API, as `gh api <arguments>` does.
pub trait GitHub {
    fn api(&self, arguments: &[&str]) -> Result<String, String>;
}

/// The `gh` command line, authenticated by `GH_TOKEN`.
pub struct GhCli;

impl GitHub for GhCli {
    fn api(&self, arguments: &[&str]) -> Result<String, String> {
        let output = Command::new("gh")
            .arg("api")
            .args(arguments)
            .output()
            .map_err(|error| format!("cannot run gh: {error}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(format!(
                "gh api {}: {}",
                arguments.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    TagName,
    AnnotatedTag,
    Signature,
    OnMain,
    CiPassed,
    Changelog,
}

impl fmt::Display for Gate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Gate::TagName => "tag name",
            Gate::AnnotatedTag => "annotated tag",
            Gate::Signature => "verified tag signature",
            Gate::OnMain => "commit on main",
            Gate::CiPassed => "CI passed check",
            Gate::Changelog => "changelog section",
        };
        formatter.write_str(name)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub gate: Gate,
    pub reason: String,
}

/// The gates a tag passed and the ones it failed, each in the order they are checked.
#[derive(Debug, Default)]
pub struct Report {
    pub passed: Vec<Gate>,
    pub failed: Vec<Failure>,
}

impl Report {
    fn pass(&mut self, gate: Gate) {
        self.passed.push(gate);
    }

    fn fail(&mut self, gate: Gate, reason: impl Into<String>) {
        self.failed.push(Failure {
            gate,
            reason: reason.into(),
        });
    }
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for gate in &self.passed {
            writeln!(formatter, "Release gate passed: {gate}")?;
        }
        for failure in &self.failed {
            writeln!(
                formatter,
                "Release gate failed: {}: {}",
                failure.gate, failure.reason
            )?;
        }
        Ok(())
    }
}

/// Checks every gate of `tag` in `repository` (`owner/name`); `changelog` is the text of
/// `CHANGELOG.md`, or `None` when the file is missing.
pub fn check(
    tag: &str,
    repository: &str,
    changelog_text: Option<&str>,
    github: &dyn GitHub,
) -> Report {
    let mut report = Report::default();
    let version = tag
        .strip_prefix('v')
        .filter(|version| changelog::is_release_version(version));
    match version {
        Some(_) => report.pass(Gate::TagName),
        None => report.fail(
            Gate::TagName,
            format!("{tag:?} is not \"v\" and a release version such as v1.2.3"),
        ),
    }
    match tagged_commit(tag, repository, github, &mut report) {
        Ok(commit) => {
            check_on_main(&commit, repository, github, &mut report);
            check_ci_passed(&commit, repository, github, &mut report);
        }
        Err(reason) => {
            report.fail(Gate::OnMain, reason.clone());
            report.fail(Gate::CiPassed, reason);
        }
    }
    check_changelog(tag, version, changelog_text, &mut report);
    report
}

/// Checks the annotated tag and signature gates and returns the tagged commit.
fn tagged_commit(
    tag: &str,
    repository: &str,
    github: &dyn GitHub,
    report: &mut Report,
) -> Result<String, String> {
    let reference = github
        .api(&[
            &format!("repos/{repository}/git/ref/tags/{tag}"),
            "--jq",
            ".object.type + \" \" + .object.sha",
        ])
        .map_err(|error| format!("cannot read tag {tag}: {error}"));
    let reference = match reference {
        Ok(reference) => reference,
        Err(reason) => {
            report.fail(Gate::AnnotatedTag, reason.clone());
            report.fail(Gate::Signature, reason.clone());
            return Err(reason);
        }
    };
    match reference.split_once(' ') {
        Some(("commit", commit)) => {
            report.fail(
                Gate::AnnotatedTag,
                format!(
                    "{tag} is a lightweight tag; push an annotated, signed tag made with git tag -s"
                ),
            );
            report.fail(
                Gate::Signature,
                format!("{tag} is a lightweight tag, which carries no signature"),
            );
            Ok(commit.to_string())
        }
        Some(("tag", object)) => {
            report.pass(Gate::AnnotatedTag);
            annotated_commit(tag, object, repository, github, report)
        }
        _ => {
            let reason = format!("GitHub describes tag {tag} as {reference:?}");
            report.fail(Gate::AnnotatedTag, reason.clone());
            report.fail(Gate::Signature, reason.clone());
            Err(reason)
        }
    }
}

/// Checks the signature of the annotated tag object `object` and returns its commit.
fn annotated_commit(
    tag: &str,
    object: &str,
    repository: &str,
    github: &dyn GitHub,
    report: &mut Report,
) -> Result<String, String> {
    let details = github
        .api(&[
            &format!("repos/{repository}/git/tags/{object}"),
            "--jq",
            "[.object.type, .object.sha, .verification.verified, .verification.reason] | @tsv",
        ])
        .map_err(|error| format!("cannot read the tag object of {tag}: {error}"));
    let details = match details {
        Ok(details) => details,
        Err(reason) => {
            report.fail(Gate::Signature, reason.clone());
            return Err(reason);
        }
    };
    let fields: Vec<&str> = details.split('\t').collect();
    let [kind, commit, verified, reason] = fields[..] else {
        let reason = format!("GitHub describes the tag object of {tag} as {details:?}");
        report.fail(Gate::Signature, reason.clone());
        return Err(reason);
    };
    if verified == "true" {
        report.pass(Gate::Signature);
    } else {
        report.fail(
            Gate::Signature,
            format!(
                "GitHub does not verify the signature of {tag} (reason: {reason}); sign it with a key the tagger registered on GitHub"
            ),
        );
    }
    if kind == "commit" {
        Ok(commit.to_string())
    } else {
        Err(format!("{tag} points to a {kind}, not to a commit"))
    }
}

fn check_on_main(commit: &str, repository: &str, github: &dyn GitHub, report: &mut Report) {
    match github.api(&[
        &format!("repos/{repository}/compare/{commit}...main"),
        "--jq",
        ".status",
    ]) {
        Ok(status) if status == "identical" || status == "ahead" => report.pass(Gate::OnMain),
        Ok(status) => report.fail(
            Gate::OnMain,
            format!("{commit} is not on main (compare status: {status})"),
        ),
        Err(error) => report.fail(Gate::OnMain, error),
    }
}

fn check_ci_passed(commit: &str, repository: &str, github: &dyn GitHub, report: &mut Report) {
    let check_name = format!("check_name={CI_CHECK}");
    let runs = github.api(&[
        "--method",
        "GET",
        &format!("repos/{repository}/commits/{commit}/check-runs"),
        "-f",
        &check_name,
        "-f",
        "filter=all",
        "--jq",
        ".check_runs[] | (.conclusion // .status)",
    ]);
    match runs {
        Ok(runs) if runs.lines().any(|run| run.trim() == "success") => report.pass(Gate::CiPassed),
        Ok(runs) => {
            let seen: Vec<&str> = runs
                .lines()
                .map(str::trim)
                .filter(|run| !run.is_empty())
                .collect();
            let seen = if seen.is_empty() {
                "none".to_string()
            } else {
                seen.join(", ")
            };
            report.fail(
                Gate::CiPassed,
                format!("{commit} has no successful \"{CI_CHECK}\" check (found: {seen})"),
            );
        }
        Err(error) => report.fail(Gate::CiPassed, error),
    }
}

fn check_changelog(
    tag: &str,
    version: Option<&str>,
    changelog_text: Option<&str>,
    report: &mut Report,
) {
    let Some(version) = version else {
        report.fail(
            Gate::Changelog,
            format!(
                "{tag:?} names no release version to look up in {}",
                changelog::FILE
            ),
        );
        return;
    };
    let Some(text) = changelog_text else {
        report.fail(Gate::Changelog, format!("{} is missing", changelog::FILE));
        return;
    };
    match changelog::section(text, version) {
        Ok(_) => report.pass(Gate::Changelog),
        Err(error) => report.fail(Gate::Changelog, error.to_string()),
    }
}
