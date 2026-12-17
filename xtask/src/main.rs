use std::path::Path;
use std::process::ExitCode;

use xtask::recreate::{self, GhCli, ThreadSleeper};
use xtask::{repository_root, sign, size};

const USAGE: &str = "Usage: cargo xtask <task>\n\nTasks:\n  size-gate <file> [--max-bytes N]   fail when <file> is larger than N bytes (default 6 MiB)\n  recreate-repo --source OWNER/REPO --target OWNER/REPO --rules FILE [--dry-run]\n                                     copy a repository into an empty one\n  recreate-repo --audit --rules FILE --target OWNER/REPO\n                                     check a repository against the rule file\n  sign-setup <setup> <version>       sign <setup> for <version> with the minisign key in\n                                     MINISIGN_KEY (password in MINISIGN_PASSWORD)";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["recreate-repo", rest @ ..] => run_recreate(rest),
        ["size-gate", file] => run_size_gate(file, size::MAX_PROGRAM_BYTES),
        ["size-gate", file, "--max-bytes", limit] => match limit.parse() {
            Ok(limit) => run_size_gate(file, limit),
            Err(_) => usage_error(&format!("Not a byte count: {limit}")),
        },
        ["sign-setup", setup, version] => run_sign_setup(setup, version),
        [name, ..] if !["size-gate", "recreate-repo", "sign-setup"].contains(name) => {
            usage_error(&format!("Unknown task: {name}"))
        }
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
    let source = repository_root().join(sign::PUBLIC_KEY_SOURCE);
    let result = std::fs::read_to_string(&source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))
        .and_then(|text| sign::embedded_public_key(&text).map_err(|error| error.to_string()))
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

fn run_recreate(arguments: &[&str]) -> ExitCode {
    let code = recreate::run(
        arguments,
        &mut GhCli,
        &mut ThreadSleeper,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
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
