use std::path::Path;
use std::process::ExitCode;

use xtask::{changelog, gates, prep, repository_root, sign, size};

const USAGE: &str = "Usage: cargo xtask <task>\n\nTasks:\n  size-gate <file> [--max-bytes N]   fail when <file> is larger than N bytes (default 6 MiB)\n  sign-setup <setup> <version>       sign <setup> for <version> with the minisign key in\n                                     MINISIGN_KEY (password in MINISIGN_PASSWORD)\n  verify-setup <setup> <version>     check <setup>.minisig as the program's updater does\n  changelog-section <version>        print the CHANGELOG.md section of <version>\n                    [--changelog <file>]\n  release-prep <version>             bump the version, date the CHANGELOG.md section and\n               [--date yyyy-mm-dd]   commit both\n  release-gates <tag>                check <tag> of GITHUB_REPOSITORY before a release";

const TASKS: [&str; 6] = [
    "size-gate",
    "sign-setup",
    "verify-setup",
    "changelog-section",
    "release-prep",
    "release-gates",
];
/// The repository `release-gates` checks when `GITHUB_REPOSITORY` is not set.
const DEFAULT_REPOSITORY: &str = "aeternus-oss/dongleless";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["size-gate", file] => run_size_gate(file, size::MAX_PROGRAM_BYTES),
        ["size-gate", file, "--max-bytes", limit] => match limit.parse() {
            Ok(limit) => run_size_gate(file, limit),
            Err(_) => usage_error(&format!("Not a byte count: {limit}")),
        },
        ["sign-setup", setup, version] => run_sign_setup(setup, version),
        ["verify-setup", setup, version] => run_verify_setup(setup, version),
        ["changelog-section", version] => {
            run_changelog_section(version, &repository_root().join(changelog::FILE))
        }
        ["changelog-section", version, "--changelog", file] => {
            run_changelog_section(version, Path::new(file))
        }
        ["release-prep", version] => run_release_prep(version, &prep::today()),
        ["release-prep", version, "--date", date] => run_release_prep(version, date),
        ["release-gates", tag] => run_release_gates(tag),
        [name, ..] if !TASKS.contains(name) => usage_error(&format!("Unknown task: {name}")),
        _ => usage_error(""),
    }
}

fn usage_error(message: &str) -> ExitCode {
    if message.is_empty() {
        eprintln!("{USAGE}");
    } else {
        eprintln!("{message}\n\n{USAGE}");
    }
    ExitCode::from(2)
}

fn run_size_gate(file: &str, limit: u64) -> ExitCode {
    let result = size::check(Path::new(file), limit)
        .map(|bytes| format!("{file} is {bytes} bytes, within the limit of {limit} bytes"));
    report(result.map_err(|error| error.to_string()))
}

fn run_sign_setup(setup: &str, version: &str) -> ExitCode {
    let secret_key = std::env::var(sign::SECRET_KEY_VARIABLE).unwrap_or_default();
    let password = std::env::var(sign::PASSWORD_VARIABLE).ok();
    let result = public_key()
        .and_then(|public_key| {
            sign::sign_setup(
                Path::new(setup),
                version,
                &secret_key,
                password.as_deref(),
                &public_key,
            )
            .map_err(|error| error.to_string())
        })
        .map(|signature| {
            format!(
                "Signed {setup} for version {version}: {}",
                signature.display()
            )
        });
    report(result)
}

fn public_key() -> Result<String, String> {
    let source = repository_root().join(sign::PUBLIC_KEY_SOURCE);
    std::fs::read_to_string(&source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))
        .and_then(|text| sign::embedded_public_key(&text).map_err(|error| error.to_string()))
}

fn run_verify_setup(setup: &str, version: &str) -> ExitCode {
    let result = public_key()
        .and_then(|public_key| {
            sign::verify_setup(Path::new(setup), version, &public_key)
                .map_err(|error| format!("{setup}: {error}"))
        })
        .map(|()| format!("{setup} carries a valid signature for version {version}"));
    report(result)
}

/// Prints only the section on stdout, so the release notes can take it as it is.
fn run_changelog_section(version: &str, file: &Path) -> ExitCode {
    let result = std::fs::read_to_string(file)
        .map_err(|error| format!("cannot read {}: {error}", file.display()))
        .and_then(|text| changelog::section(&text, version).map_err(|error| error.to_string()));
    report(result)
}

fn run_release_prep(version: &str, date: &str) -> ExitCode {
    report(prep::prepare(&repository_root(), version, date).map_err(|error| error.to_string()))
}

fn run_release_gates(tag: &str) -> ExitCode {
    let repository = std::env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|repository| !repository.is_empty())
        .unwrap_or_else(|| DEFAULT_REPOSITORY.to_string());
    let changelog_text = std::fs::read_to_string(repository_root().join(changelog::FILE)).ok();
    let outcome = gates::check(tag, &repository, changelog_text.as_deref(), &gates::GhCli);
    for gate in &outcome.passed {
        println!("Release gate passed: {gate}");
    }
    for failure in &outcome.failed {
        eprintln!(
            "::error title=Release gate failed::{}: {}",
            failure.gate, failure.reason
        );
    }
    if outcome.failed.is_empty() {
        println!("{tag} of {repository} passed every release gate");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn report(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
