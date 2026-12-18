#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

use dongleless::{app, inspect, texts::Texts};

const USAGE: &str = "usage: dongleless [tray [--welcome] | inspect-connect | --quit | --version]";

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
                attach_console();
                eprintln!("{USAGE}");
                2
            }
        },
    }
}

/// A windows-subsystem program has no console of its own to print to.
fn attach_console() {
    #[cfg(windows)]
    dongleless::win32::shell::attach_parent_console();
}

fn main() {
    app::init_logging();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(dispatch(&arguments));
}
