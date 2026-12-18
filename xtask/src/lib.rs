//! Build tasks for Dongleless, run with `cargo xtask <task>`.

pub mod changelog;
pub mod gates;
pub mod json;
pub mod prep;
pub mod settings;
pub mod sign;
pub mod size;

use std::path::{Path, PathBuf};

/// The repository root: the folder that holds this crate's folder.
pub fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the xtask crate lives in a folder of the repository")
        .to_path_buf()
}
