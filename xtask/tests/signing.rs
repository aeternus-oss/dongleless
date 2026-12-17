//! Checks that `cargo xtask sign-setup` signs a setup so the program's updater accepts it: an
//! SLH-DSA minisign signature, verified with minisign-verify, whose trusted comment binds the
//! version. The key comes from the environment and never from the command line.

mod support;

use std::process::Command;

use support::{read, root};
use xtask::sign::{self, Error};

struct Signer {
    secret_key: String,
    public_key: String,
}

impl Signer {
    fn new() -> Self {
        Self::with(minisign::KeyAlgorithm::SlhDsa)
    }

    fn with(algorithm: minisign::KeyAlgorithm) -> Self {
        let pair = minisign::KeyPair::generate_unencrypted_keypair(algorithm).unwrap();
        Self {
            secret_key: pair.sk.to_box(None).unwrap().to_string(),
            public_key: pair.pk.to_box().unwrap().to_string(),
        }
    }
}

fn setup_file(folder: &tempfile::TempDir) -> std::path::PathBuf {
    let setup = folder.path().join("Dongleless-Setup-1.2.3.exe");
    std::fs::write(&setup, b"MZ pretend setup").unwrap();
    setup
}

fn verify(setup: &std::path::Path, public_key: &str) -> minisign_verify::Signature {
    let signature_text = std::fs::read_to_string(sign::signature_path(setup)).unwrap();
    let signature = minisign_verify::Signature::decode(&signature_text).unwrap();
    minisign_verify::PublicKey::decode(public_key)
        .unwrap()
        .verify(&std::fs::read(setup).unwrap(), &signature, false)
        .unwrap();
    signature
}

#[test]
fn the_signature_sits_next_to_the_setup_as_minisig() {
    assert_eq!(
        sign::signature_path(std::path::Path::new("dist/Dongleless-Setup-1.2.3.exe")),
        std::path::Path::new("dist/Dongleless-Setup-1.2.3.exe.minisig")
    );
}

#[test]
fn a_signed_setup_verifies_with_minisign_verify_and_names_its_version() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let written = sign::sign_setup(
        &setup,
        "1.2.3",
        &signer.secret_key,
        None,
        &signer.public_key,
    )
    .unwrap();
    assert_eq!(written, sign::signature_path(&setup));
    let signature = verify(&setup, &signer.public_key);
    assert_eq!(signature.trusted_comment(), "version:1.2.3");
}

#[test]
fn a_secret_key_without_its_comment_line_is_accepted() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let bare = signer.secret_key.lines().nth(1).unwrap().to_string();
    sign::sign_setup(&setup, "1.2.3", &bare, None, &signer.public_key).unwrap();
    verify(&setup, &signer.public_key);
}

#[test]
fn an_empty_secret_key_fails_and_writes_nothing() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let error = sign::sign_setup(&setup, "1.2.3", " \n", None, &signer.public_key).unwrap_err();
    assert!(matches!(error, Error::MissingSecretKey), "{error}");
    assert!(!sign::signature_path(&setup).exists());
}

#[test]
fn a_key_that_is_not_the_programs_key_fails_and_writes_nothing() {
    let signer = Signer::new();
    let other = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let error =
        sign::sign_setup(&setup, "1.2.3", &signer.secret_key, None, &other.public_key).unwrap_err();
    assert!(matches!(error, Error::WrongKey), "{error}");
    assert!(!sign::signature_path(&setup).exists());
}

#[test]
fn a_version_that_is_not_a_release_version_fails() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    for version in ["", "1.2", "v1.2.3", "1.2.3\ntimestamp:0", "1.2.3-rc.1"] {
        let error = sign::sign_setup(
            &setup,
            version,
            &signer.secret_key,
            None,
            &signer.public_key,
        )
        .unwrap_err();
        assert!(matches!(error, Error::Version(_)), "{version:?}: {error}");
    }
    assert!(!sign::signature_path(&setup).exists());
}

#[test]
fn errors_never_print_the_secret_key() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let encoded = signer.secret_key.lines().nth(1).unwrap();
    let truncated = &encoded[..encoded.len() / 2];
    for broken in [truncated.to_string(), format!("{truncated}!{truncated}")] {
        let error =
            sign::sign_setup(&setup, "1.2.3", &broken, None, &signer.public_key).unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(truncated), "{shown}");
    }
}

#[test]
fn the_public_key_is_read_from_the_program() {
    let key = sign::embedded_public_key(&read("src/update.rs")).unwrap();
    let lines: Vec<&str> = key.lines().collect();
    assert_eq!(lines.len(), 2, "{key}");
    assert!(lines[0].starts_with("untrusted comment: "), "{key}");
    minisign_verify::PublicKey::decode(&key).unwrap();
    let decoded = minisign::PublicKeyBox::from_string(&key)
        .unwrap()
        .into_public_key()
        .unwrap();
    assert_eq!(decoded.algorithm(), minisign::KeyAlgorithm::SlhDsa);
}

#[test]
fn a_source_without_the_public_key_is_an_error() {
    assert!(matches!(
        sign::embedded_public_key("pub const OTHER: &str = \"x\";"),
        Err(Error::PublicKeyNotFound)
    ));
}

fn sign_command(setup: &std::path::Path, version: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .arg("sign-setup")
        .arg(setup)
        .arg(version)
        .current_dir(root())
        .env_remove(sign::SECRET_KEY_VARIABLE)
        .env_remove(sign::PASSWORD_VARIABLE);
    command
}

#[test]
fn the_task_fails_without_the_secret_in_the_environment() {
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let output = sign_command(&setup, "1.2.3").output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(sign::SECRET_KEY_VARIABLE), "{stderr}");
    assert!(!sign::signature_path(&setup).exists());
}

#[test]
fn the_task_refuses_a_key_other_than_the_programs() {
    let signer = Signer::new();
    let folder = tempfile::tempdir().unwrap();
    let setup = setup_file(&folder);
    let output = sign_command(&setup, "1.2.3")
        .env(sign::SECRET_KEY_VARIABLE, &signer.secret_key)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!sign::signature_path(&setup).exists());
}
