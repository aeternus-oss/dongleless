use std::path::Path;
use std::process::ExitCode;

use xtask::recreate::{self, GhCli, ThreadSleeper};
use xtask::{messages, size};

const USAGE: &str = "Usage: cargo xtask <task>\n\nTasks:\n  messages [--check]                 write installer/messages.iss from locales/*/installer.ftl\n  size-gate <file> [--max-bytes N]   fail when <file> is larger than N bytes (default 6 MiB)\n  recreate-repo --source OWNER/REPO --target OWNER/REPO --rules FILE [--dry-run]\n                                     copy a repository into an empty one\n  recreate-repo --audit --rules FILE --target OWNER/REPO\n                                     check a repository against the rule file";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["messages"] => run_messages(false),
        ["messages", "--check"] => run_messages(true),
        ["recreate-repo", rest @ ..] => run_recreate(rest),
        ["size-gate", file] => run_size_gate(file, size::MAX_PROGRAM_BYTES),
        ["size-gate", file, "--max-bytes", limit] => match limit.parse() {
            Ok(limit) => run_size_gate(file, limit),
            Err(_) => usage_error(&format!("Not a byte count: {limit}")),
        },
        [name, ..] if !["messages", "size-gate", "recreate-repo"].contains(name) => {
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

fn run_messages(check_only: bool) -> ExitCode {
    let root = xtask::repository_root();
    let result = if check_only {
        messages::check(&root).map(|()| format!("{} is up to date", messages::OUTPUT))
    } else {
        messages::write(&root).map(|()| format!("Wrote {}", messages::OUTPUT))
    };
    report(result.map_err(|error| error.to_string()))
}

fn run_size_gate(file: &str, limit: u64) -> ExitCode {
    let result = size::check(Path::new(file), limit)
        .map(|bytes| format!("{file} is {bytes} bytes, within the limit of {limit} bytes"));
    report(result.map_err(|error| error.to_string()))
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
