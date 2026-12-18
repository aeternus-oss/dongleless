//! Signs a release setup with minisign so that the program's updater runs it: the trusted
//! comment is exactly `version:<version>`, and the key must be the one `src/update.rs` embeds.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The environment variable that holds the minisign secret key, with or without its comment line.
pub const SECRET_KEY_VARIABLE: &str = "MINISIGN_KEY";
/// The environment variable that holds the secret key's password; empty for an unencrypted key.
pub const PASSWORD_VARIABLE: &str = "MINISIGN_PASSWORD";
/// The program source that embeds the release public key.
pub const PUBLIC_KEY_SOURCE: &str = "src/update.rs";

const PUBLIC_KEY_START: &str = "pub const PUBLIC_KEY: &str = \"";
const SECRET_KEY_COMMENT: &str = "untrusted comment: minisign secret key";

#[derive(Debug)]
pub enum Error {
    MissingSecretKey,
    UnreadableSecretKey(String),
    PublicKeyNotFound,
    UnreadablePublicKey(String),
    WrongKey,
    Version(String),
    Read { path: PathBuf, source: io::Error },
    Write { path: PathBuf, source: io::Error },
    Sign(String),
    Verify(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::MissingSecretKey => write!(
                formatter,
                "{SECRET_KEY_VARIABLE} is empty: a release setup must be signed"
            ),
            Error::UnreadableSecretKey(reason) => {
                write!(formatter, "cannot read the secret key: {reason}")
            }
            Error::PublicKeyNotFound => {
                write!(formatter, "{PUBLIC_KEY_SOURCE} has no PUBLIC_KEY constant")
            }
            Error::UnreadablePublicKey(reason) => {
                write!(formatter, "cannot read the public key: {reason}")
            }
            Error::WrongKey => write!(
                formatter,
                "the secret key does not match the public key in {PUBLIC_KEY_SOURCE}"
            ),
            Error::Version(version) => write!(
                formatter,
                "{version:?} is not a release version such as 1.2.3"
            ),
            Error::Read { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            Error::Write { path, source } => {
                write!(formatter, "cannot write {}: {source}", path.display())
            }
            Error::Sign(reason) => write!(formatter, "cannot sign: {reason}"),
            Error::Verify(reason) => {
                write!(formatter, "the new signature does not verify: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Where the signature of `setup` goes: next to it, with `.minisig` appended.
pub fn signature_path(setup: &Path) -> PathBuf {
    let mut name = setup.as_os_str().to_owned();
    name.push(".minisig");
    PathBuf::from(name)
}

/// The two-line public key the program embeds as `PUBLIC_KEY` in `update_source`.
pub fn embedded_public_key(update_source: &str) -> Result<String, Error> {
    let (_, rest) = update_source
        .split_once(PUBLIC_KEY_START)
        .ok_or(Error::PublicKeyNotFound)?;
    let (key, _) = rest.split_once('"').ok_or(Error::PublicKeyNotFound)?;
    Ok(key.to_string())
}

/// Signs `setup` for `version` and writes the signature next to it, after checking that the
/// secret key belongs to `public_key` and that the signature verifies as the program checks it.
pub fn sign_setup(
    setup: &Path,
    version: &str,
    secret_key: &str,
    password: Option<&str>,
    public_key: &str,
) -> Result<PathBuf, Error> {
    check_version(version)?;
    let secret_key = decode_secret_key(secret_key, password)?;
    let public_key_box = minisign::PublicKeyBox::from_string(public_key)
        .and_then(minisign::PublicKeyBox::into_public_key)
        .map_err(|error| Error::UnreadablePublicKey(error.to_string()))?;
    let derived = minisign::PublicKey::from_secret_key(&secret_key)
        .map_err(|error| Error::Sign(error.to_string()))?;
    if derived != public_key_box {
        return Err(Error::WrongKey);
    }
    let bytes = fs::read(setup).map_err(|source| Error::Read {
        path: setup.to_path_buf(),
        source,
    })?;
    let trusted_comment = format!("version:{version}");
    let signature = minisign::sign(
        Some(&public_key_box),
        &secret_key,
        bytes.as_slice(),
        Some(&trusted_comment),
        None,
    )
    .map_err(|error| Error::Sign(error.to_string()))?
    .to_string();
    verify_like_the_program(&bytes, &signature, public_key, &trusted_comment)?;
    let path = signature_path(setup);
    fs::write(&path, signature).map_err(|source| Error::Write {
        path: path.clone(),
        source,
    })?;
    Ok(path)
}

/// Checks `setup` against the signature next to it as the program's updater does: signed by
/// `public_key`, with the trusted comment of `version`.
pub fn verify_setup(setup: &Path, version: &str, public_key: &str) -> Result<(), Error> {
    check_version(version)?;
    let bytes = fs::read(setup).map_err(|source| Error::Read {
        path: setup.to_path_buf(),
        source,
    })?;
    let signature_file = signature_path(setup);
    let signature = fs::read_to_string(&signature_file).map_err(|source| Error::Read {
        path: signature_file.clone(),
        source,
    })?;
    verify_like_the_program(
        &bytes,
        &signature,
        public_key,
        &format!("version:{version}"),
    )
}

/// Only stable versions are released, and the version must not escape the trusted comment.
fn check_version(version: &str) -> Result<(), Error> {
    let parts: Vec<&str> = version.split('.').collect();
    let stable = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    if stable {
        Ok(())
    } else {
        Err(Error::Version(version.to_string()))
    }
}

/// Accepts the key file's text, or only its encoded line as a secret store may hold it.
fn decode_secret_key(text: &str, password: Option<&str>) -> Result<minisign::SecretKey, Error> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Error::MissingSecretKey);
    }
    let boxed = if trimmed.starts_with("untrusted comment:") {
        trimmed.to_string()
    } else {
        format!("{SECRET_KEY_COMMENT}\n{trimmed}")
    };
    let secret_box = minisign::SecretKeyBox::from_string(&boxed)
        .map_err(|error| Error::UnreadableSecretKey(scrub(&error.to_string(), trimmed)))?;
    let decoded = match password.filter(|password| !password.is_empty()) {
        Some(password) => secret_box.into_secret_key(Some(password.to_string())),
        None => secret_box.into_unencrypted_secret_key(),
    };
    decoded.map_err(|error| Error::UnreadableSecretKey(scrub(&error.to_string(), trimmed)))
}

/// Drops a message that quotes any line of the secret key.
fn scrub(message: &str, secret_key: &str) -> String {
    let leaks = secret_key
        .lines()
        .map(str::trim)
        .filter(|line| line.len() >= 8 && !line.starts_with("untrusted comment:"))
        .any(|line| message.contains(line));
    if leaks {
        "the key is malformed".to_string()
    } else {
        message.to_string()
    }
}

/// The same check as the program's `verify_setup`, with the same minisign-verify crate.
fn verify_like_the_program(
    bytes: &[u8],
    signature: &str,
    public_key: &str,
    trusted_comment: &str,
) -> Result<(), Error> {
    let public_key = minisign_verify::PublicKey::decode(public_key)
        .map_err(|error| Error::UnreadablePublicKey(error.to_string()))?;
    let signature = minisign_verify::Signature::decode(signature)
        .map_err(|error| Error::Verify(error.to_string()))?;
    public_key
        .verify(bytes, &signature, false)
        .map_err(|error| Error::Verify(error.to_string()))?;
    if signature.trusted_comment().trim() != trusted_comment {
        return Err(Error::Verify(format!(
            "the trusted comment is {:?}",
            signature.trusted_comment()
        )));
    }
    Ok(())
}
