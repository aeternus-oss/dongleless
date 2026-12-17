use std::process::Command;

#[test]
fn version_flag_prints_the_release_version_and_exits_zero() {
    let output = Command::new(env!("CARGO_BIN_EXE_Dongleless"))
        .arg("--version")
        .output()
        .expect("the binary starts");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "0.4.0");
}
