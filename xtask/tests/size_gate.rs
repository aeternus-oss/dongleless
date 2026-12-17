//! Checks that the size gate fails a program above its limit and that CI runs it.

mod support;

use std::process::Command;

use support::{root, workflow};
use xtask::size::{self, MAX_PROGRAM_BYTES};

const PROGRAM: &str = "target/x86_64-pc-windows-msvc/release/Dongleless.exe";

/// A minimal 64-bit Windows program with one section holding its import and
/// delay-load import tables, naming `imports` and `delayed`.
fn program(imports: &[&str], delayed: &[&str]) -> Vec<u8> {
    const HEADERS: usize = 0x200;
    const SECTION_RVA: u32 = 0x1000;
    const OPTIONAL: usize = 0x58;

    let mut section = Vec::new();
    let import_table = SECTION_RVA;
    let delay_table = import_table + 20 * (imports.len() as u32 + 1);
    let mut name_rva = delay_table + 32 * (delayed.len() as u32 + 1);
    let mut names = Vec::new();
    let mut place = |name: &str| {
        let rva = name_rva;
        names.extend_from_slice(name.as_bytes());
        names.push(0);
        name_rva += name.len() as u32 + 1;
        rva
    };
    for name in imports {
        let mut descriptor = [0; 20];
        descriptor[12..16].copy_from_slice(&place(name).to_le_bytes());
        section.extend(descriptor);
    }
    section.extend([0; 20]);
    for name in delayed {
        let mut descriptor = [0; 32];
        descriptor[0] = 1;
        descriptor[4..8].copy_from_slice(&place(name).to_le_bytes());
        section.extend(descriptor);
    }
    section.extend([0; 32]);
    section.extend(names);

    let mut file = vec![0; HEADERS];
    let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"MZ");
    put(0x3c, &0x40u32.to_le_bytes());
    put(0x40, b"PE\0\0");
    put(0x44, &0x8664u16.to_le_bytes()); // x86-64
    put(0x46, &1u16.to_le_bytes()); // one section
    put(0x54, &240u16.to_le_bytes()); // optional header size
    put(OPTIONAL, &0x20bu16.to_le_bytes()); // PE32+
    put(OPTIONAL + 108, &16u32.to_le_bytes()); // data directories
    put(OPTIONAL + 112 + 8, &import_table.to_le_bytes());
    put(OPTIONAL + 112 + 13 * 8, &delay_table.to_le_bytes());
    let header = OPTIONAL + 240;
    put(header + 8, &(section.len() as u32).to_le_bytes());
    put(header + 12, &SECTION_RVA.to_le_bytes());
    put(header + 16, &(section.len() as u32).to_le_bytes());
    put(header + 20, &(HEADERS as u32).to_le_bytes());
    file.extend(section);
    file
}

fn written(content: &[u8]) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().expect("a temporary file");
    std::fs::write(file.path(), content).expect("the fixture is written");
    file
}

fn clean_program() -> tempfile::NamedTempFile {
    written(&program(&["KERNEL32.dll", "USER32.dll"], &["SHELL32.dll"]))
}

fn bytes(file: &tempfile::NamedTempFile) -> u64 {
    std::fs::metadata(file.path())
        .expect("the fixture exists")
        .len()
}

fn path(file: &tempfile::NamedTempFile) -> &str {
    file.path().to_str().expect("a UTF-8 path")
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
    let file = clean_program();
    let limit = bytes(&file);
    assert_eq!(size::check(file.path(), limit).unwrap(), limit);
}

#[test]
fn a_file_one_byte_over_the_limit_fails() {
    let file = clean_program();
    let error = size::check(file.path(), bytes(&file) - 1).unwrap_err();
    assert!(error.to_string().contains("over the limit"), "{error}");
}

#[test]
fn a_missing_file_fails() {
    assert!(size::check(&root().join("no-such-program.exe"), MAX_PROGRAM_BYTES).is_err());
}

#[test]
fn a_program_importing_the_vc_runtime_fails_naming_each_dll() {
    let cases: [(&[&str], &[&str], &str); 3] = [
        (
            &["KERNEL32.dll", "VCRUNTIME140.dll"],
            &[],
            "VCRUNTIME140.dll",
        ),
        (
            &["msvcp140.dll", "vcruntime140_1.dll"],
            &[],
            "msvcp140.dll, vcruntime140_1.dll",
        ),
        (&["KERNEL32.dll"], &["MSVCP140.dll"], "MSVCP140.dll"),
    ];
    for (imports, delayed, named) in cases {
        let file = written(&program(imports, delayed));
        let error = size::check(file.path(), MAX_PROGRAM_BYTES).unwrap_err();
        assert!(
            error.to_string().ends_with(&format!("runtime: {named}")),
            "{error}"
        );
    }
}

#[test]
fn a_file_whose_imports_cannot_be_read_fails() {
    let whole = program(&["KERNEL32.dll"], &[]);
    for content in [
        &b"not a program"[..],
        b"MZ",
        &whole[..0x190],
        &whole[..0x205],
    ] {
        let file = written(content);
        let error = size::check(file.path(), MAX_PROGRAM_BYTES).unwrap_err();
        assert!(
            error.to_string().contains("not a readable Windows program"),
            "{error}"
        );
    }
}

#[test]
fn the_command_fails_a_build_above_an_overridden_limit() {
    let file = clean_program();
    let limit = (bytes(&file) - 1).to_string();
    let output = size_gate(&[path(&file), "--max-bytes", &limit]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("over the limit"));
}

#[test]
fn the_command_fails_a_build_importing_the_vc_runtime() {
    let file = written(&program(&["VCRUNTIME140.dll"], &[]));
    let output = size_gate(&[path(&file)]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("VCRUNTIME140.dll"));
}

#[test]
fn the_command_passes_a_program_within_the_default_limit() {
    let file = clean_program();
    let output = size_gate(&[path(&file)]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("6291456"));
}

#[test]
fn the_command_rejects_a_malformed_limit() {
    let file = clean_program();
    let output = size_gate(&[path(&file), "--max-bytes", "six"]);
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
