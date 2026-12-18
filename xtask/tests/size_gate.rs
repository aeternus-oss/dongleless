//! Checks that the size gate fails a program above its limit or needing the VC runtime,
//! and that CI runs it.

mod support;

use std::process::Command;

use support::{root, workflow};
use xtask::size::{self, MAX_PROGRAM_BYTES};

const PROGRAM: &str = "target/x86_64-pc-windows-msvc/release/Dongleless.exe";

fn size_gate(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("size-gate")
        .args(arguments)
        .output()
        .expect("xtask starts")
}

/// A minimal PE32+ program importing `imports`, and `delayed` through the delay table.
fn program(imports: &[&str], delayed: &[&str]) -> Vec<u8> {
    const SECTION_RVA: u32 = 0x1000;
    const SECTION_OFFSET: u32 = 0x200;
    const PE: usize = 0x40;
    const OPTIONAL: usize = PE + 24;
    const OPTIONAL_SIZE: usize = 240;
    let put16 = |file: &mut Vec<u8>, at: usize, value: u16| {
        file[at..at + 2].copy_from_slice(&value.to_le_bytes());
    };
    let put32 = |file: &mut Vec<u8>, at: usize, value: u32| {
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };

    let mut section = Vec::new();
    let mut tables = [0; 2];
    for (table, names, stride, name_at) in [(0, imports, 20, 12), (1, delayed, 32, 4)] {
        let name_rvas: Vec<u32> = names
            .iter()
            .map(|name| {
                let rva = SECTION_RVA + section.len() as u32;
                section.extend_from_slice(name.as_bytes());
                section.push(0);
                rva
            })
            .collect();
        tables[table] = SECTION_RVA + section.len() as u32;
        for rva in name_rvas {
            let start = section.len();
            section.resize(start + stride, 0);
            put32(&mut section, start + name_at, rva);
        }
        section.resize(section.len() + stride, 0);
    }

    let mut file = vec![0; SECTION_OFFSET as usize];
    file[..2].copy_from_slice(b"MZ");
    put32(&mut file, 0x3c, PE as u32);
    file[PE..PE + 4].copy_from_slice(b"PE\0\0");
    put16(&mut file, PE + 6, 1);
    put16(&mut file, PE + 20, OPTIONAL_SIZE as u16);
    put16(&mut file, OPTIONAL, 0x20b);
    put32(&mut file, OPTIONAL + 108, 16);
    put32(&mut file, OPTIONAL + 112 + 8, tables[0]);
    if !delayed.is_empty() {
        put32(&mut file, OPTIONAL + 112 + 13 * 8, tables[1]);
    }
    let header = OPTIONAL + OPTIONAL_SIZE;
    put32(&mut file, header + 8, section.len() as u32);
    put32(&mut file, header + 12, SECTION_RVA);
    put32(&mut file, header + 16, section.len() as u32);
    put32(&mut file, header + 20, SECTION_OFFSET);
    file.extend(section);
    file
}

fn written(bytes: &[u8]) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().expect("temporary file");
    std::fs::write(file.path(), bytes).expect("fixture written");
    file
}

fn gate_program(bytes: &[u8]) -> std::process::Output {
    let file = written(bytes);
    size_gate(&[file.path().to_str().unwrap()])
}

#[test]
fn a_program_without_the_vc_runtime_passes() {
    let output = gate_program(&program(&["KERNEL32.dll", "USER32.dll"], &["SHELL32.dll"]));
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("6291456"));
}

#[test]
fn a_program_importing_the_vc_runtime_fails_naming_the_dll() {
    for (imports, delayed, named) in [
        (
            vec!["KERNEL32.dll", "VCRUNTIME140.dll"],
            vec![],
            "VCRUNTIME140.dll",
        ),
        (vec!["vcruntime140_1.dll"], vec![], "vcruntime140_1.dll"),
        (vec!["MSVCP140.dll"], vec![], "MSVCP140.dll"),
        (
            vec!["KERNEL32.dll"],
            vec!["VCRUNTIME140.dll"],
            "VCRUNTIME140.dll",
        ),
    ] {
        let output = gate_program(&program(&imports, &delayed));
        assert_eq!(output.status.code(), Some(1), "{named}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(named));
    }
}

#[test]
fn a_file_that_is_no_program_or_is_cut_short_fails() {
    let whole = program(&["KERNEL32.dll"], &[]);
    for bytes in [
        b"not a program".to_vec(),
        whole[..whole.len() - 56].to_vec(),
    ] {
        let output = gate_program(&bytes);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("not a readable Windows program"));
    }
}

#[test]
fn the_limit_is_6_mib() {
    assert_eq!(MAX_PROGRAM_BYTES, 6 * 1024 * 1024);
}

#[test]
fn a_file_at_the_limit_passes() {
    let bytes = program(&["KERNEL32.dll"], &[]);
    let file = written(&bytes);
    let limit = bytes.len() as u64;
    assert_eq!(size::check(file.path(), limit).unwrap(), limit);
}

#[test]
fn a_file_one_byte_over_the_limit_fails() {
    let bytes = program(&["KERNEL32.dll"], &[]);
    let file = written(&bytes);
    let error = size::check(file.path(), bytes.len() as u64 - 1).unwrap_err();
    assert!(error.to_string().contains("over the limit"), "{error}");
}

#[test]
fn a_missing_file_fails() {
    assert!(size::check(&root().join("no-such-program.exe"), MAX_PROGRAM_BYTES).is_err());
}

#[test]
fn the_command_fails_a_build_above_an_overridden_limit() {
    let bytes = program(&["KERNEL32.dll"], &[]);
    let file = written(&bytes);
    let limit = (bytes.len() - 1).to_string();
    let output = size_gate(&[file.path().to_str().unwrap(), "--max-bytes", &limit]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("over the limit"));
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
