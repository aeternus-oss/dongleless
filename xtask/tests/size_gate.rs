//! Checks that the size gate fails a program above its limit and that CI runs it.

mod support;

use std::process::Command;

use support::{root, workflow};
use xtask::size::{self, MAX_PROGRAM_BYTES};

const PROGRAM: &str = "target/x86_64-pc-windows-msvc/release/Dongleless.exe";

fn license_bytes() -> u64 {
    std::fs::metadata(root().join("LICENSE"))
        .expect("LICENSE exists")
        .len()
}

fn size_gate(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("size-gate")
        .args(arguments)
        .output()
        .expect("xtask starts")
}

#[test]
fn the_limit_is_6_mib() {
    assert_eq!(MAX_PROGRAM_BYTES, 6 * 1024 * 1024);
}

#[test]
fn a_file_at_the_limit_passes() {
    let license = root().join("LICENSE");
    let limit = license_bytes();
    assert_eq!(size::check(&license, limit).unwrap(), limit);
}

#[test]
fn a_file_one_byte_over_the_limit_fails() {
    let license = root().join("LICENSE");
    let error = size::check(&license, license_bytes() - 1).unwrap_err();
    assert!(error.to_string().contains("over the limit"), "{error}");
}

#[test]
fn a_missing_file_fails() {
    assert!(size::check(&root().join("no-such-program.exe"), MAX_PROGRAM_BYTES).is_err());
}

#[test]
fn the_command_fails_a_build_above_an_overridden_limit() {
    let license = root().join("LICENSE");
    let limit = (license_bytes() - 1).to_string();
    let output = size_gate(&[license.to_str().unwrap(), "--max-bytes", &limit]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("over the limit"));
}

#[test]
fn the_command_passes_a_file_within_the_default_limit() {
    let license = root().join("LICENSE");
    let output = size_gate(&[license.to_str().unwrap()]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("6291456"));
}

#[test]
fn the_command_rejects_a_malformed_limit() {
    let license = root().join("LICENSE");
    let output = size_gate(&[license.to_str().unwrap(), "--max-bytes", "six"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn ci_gates_the_release_program_with_the_default_limit() {
    let workflow = workflow();
    let line = workflow
        .lines()
        .find(|line| line.contains("size-gate"))
        .expect("the workflow runs the size gate");
    assert!(line.contains(PROGRAM), "{line}");
    assert!(!line.contains("--max-bytes"), "{line}");
}
