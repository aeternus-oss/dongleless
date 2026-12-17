#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

use dongleless::{app, inspect, texts::Texts, update};
use velopack::VelopackApp;

const USAGE: &str = "usage: dongleless [tray | inspect-connect | --version]";

fn dispatch(arguments: &[String]) -> i32 {
    match arguments.split_first() {
        None => app::run(&Texts::for_user()),
        Some((command, rest)) => match command.as_str() {
            "tray" if rest.is_empty() => app::run(&Texts::for_user()),
            "inspect-connect" => inspect::run(rest),
            "--version" | "-V" if rest.is_empty() => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                0
            }
            "--help" | "-h" if rest.is_empty() => {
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
    update::with_install_hooks(VelopackApp::build().set_auto_apply_on_startup(false)).run();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(dispatch(&arguments));
}
