#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

use dongleless::{app, inspect, texts::Texts};

const USAGE: &str = "usage: dongleless [tray [--welcome] | inspect-connect | --quit | --version]";

/// The program has no console of its own, so what it prints needs the one it was started from.
fn attach_console() {
    #[cfg(windows)]
    dongleless::win32::shell::attach_parent_console();
}

fn dispatch(arguments: &[String]) -> i32 {
    match arguments.split_first() {
        None => app::run(&Texts::for_user(), false),
        Some((command, rest)) => match command.as_str() {
            "tray" if rest.is_empty() => app::run(&Texts::for_user(), false),
            "tray" if rest == ["--welcome"] => app::run(&Texts::for_user(), true),
            "--quit" if rest.is_empty() => app::quit(),
            "inspect-connect" => inspect::run(rest),
            "--version" | "-V" if rest.is_empty() => {
                attach_console();
                println!("{}", env!("CARGO_PKG_VERSION"));
                0
            }
            "--help" | "-h" if rest.is_empty() => {
                attach_console();
                println!("{USAGE}");
                0
            }
            _ => {
                eprintln!("{USAGE}");
                2
            }
        },
    }
}

fn main() {
    // Reading the languages can already fail, before the log is open.
    app::buffer_logging();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(dispatch(&arguments));
}
