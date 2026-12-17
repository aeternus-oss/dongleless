use std::process::Command;

#[test]
fn version_flag_prints_the_release_version_and_exits_zero() {
    let output = Command::new(env!("CARGO_BIN_EXE_Dongleless"))
        .arg("--version")
        .output()
        .expect("the binary starts");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "0.5.0");
}

#[test]
fn help_names_the_welcome_and_quit_options() {
    let output = Command::new(env!("CARGO_BIN_EXE_Dongleless"))
        .arg("--help")
        .output()
        .expect("the binary starts");
    assert!(output.status.success());
    let usage = String::from_utf8_lossy(&output.stdout);
    assert!(usage.contains("tray [--welcome]"), "{usage}");
    assert!(usage.contains("--quit"), "{usage}");
}

#[test]
fn unknown_tray_options_are_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_Dongleless"))
        .args(["tray", "--welcome", "--extra"])
        .output()
        .expect("the binary starts");
    assert_eq!(output.status.code(), Some(2));
}

#[cfg(not(windows))]
#[test]
fn quit_succeeds_when_nothing_runs() {
    let output = Command::new(env!("CARGO_BIN_EXE_Dongleless"))
        .arg("--quit")
        .output()
        .expect("the binary starts");
    assert!(output.status.success());
}
