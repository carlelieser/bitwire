//! Fetches the pinned C++ sources of the torrent adapter (ADR-0007
//! addendum). Each archive is checked against its pin before a byte of it
//! is unpacked, only the folders it is pinned for are unpacked, and
//! nothing in it is run.

mod archive;
mod error;
mod fetch;
pub mod tree;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

pub use archive::{Verified, verify};
pub use error::{Mismatch, VendorError};
pub use fetch::check_upstream;

/// Where the pins are, from the repository's root.
pub const SOURCES: &str = "crates/bw-adapter-torrent/vendor/sources.toml";
/// Where the sources are unpacked, from the repository's root; ignored by git.
pub const VENDOR: &str = ".vendor/torrent";

/// One pinned archive.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub version: String,
    pub license: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
    /// The SHA-256 of the unpacked tree's manifest (`tree`).
    pub tree_sha256: String,
    /// The archive's top folder.
    pub root: String,
    /// What of `root` is unpacked: folders and files, by relative path.
    pub keep: Vec<String>,
}

impl Source {
    /// The archive's file name, as its URL ends.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or(&self.url)
    }
}

#[derive(Deserialize)]
struct Pins {
    source: Vec<Source>,
}

/// Where an archive comes from.
#[derive(Clone, Copy, Debug)]
pub enum Origin<'a> {
    /// Its pinned URL, over HTTPS.
    Upstream,
    /// A folder holding it under its file name, already downloaded.
    Folder(&'a Path),
}

/// What `vendor` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Unpacked,
    /// The pinned archive was already unpacked.
    Current,
}

/// The pins in `path`.
pub fn load(path: &Path) -> Result<Vec<Source>, VendorError> {
    let text = fs::read_to_string(path).map_err(|error| VendorError::io("read pins", path, &error))?;
    let pins: Pins = toml::from_str(&text).map_err(|error| VendorError::Pins {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    if let Some(bad) = pins.source.iter().find(|source| !is_plain_name(&source.name)) {
        return Err(VendorError::Pins {
            path: path.to_path_buf(),
            reason: format!("source name {:?} is not a plain name", bad.name),
        });
    }
    if let Some(bad) = pins.source.iter().find(|source| !has_sums(source)) {
        return Err(VendorError::Pins {
            path: path.to_path_buf(),
            reason: format!("{}: a pinned SHA-256 is not 64 lowercase hex digits", bad.name),
        });
    }
    Ok(pins.source)
}

fn has_sums(source: &Source) -> bool {
    let is_sum =
        |sum: &str| sum.len() == 64 && sum.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    is_sum(&source.sha256) && is_sum(&source.tree_sha256)
}

fn is_plain_name(name: &str) -> bool {
    let is_allowed = |character: char| character.is_ascii_alphanumeric() || character == '-';
    !name.is_empty() && name.chars().all(is_allowed)
}

/// Unpacks `source` into `vendor/<name>` from `origin`, unless the pinned
/// tree already is there; records the tree's manifest in
/// `vendor/<name>.manifest` last.
pub fn vendor(source: &Source, vendor: &Path, origin: Origin<'_>) -> Result<Outcome, VendorError> {
    if is_current(source, vendor) {
        return Ok(Outcome::Current);
    }
    let archive = match origin {
        Origin::Folder(folder) => folder.join(source.file_name()),
        Origin::Upstream => fetch::download(source, &vendor.join("downloads"))?,
    };
    fs::create_dir_all(vendor).map_err(|error| VendorError::io("create", vendor, &error))?;
    let private = vendor.join(format!(".{}.archive", source.name));
    let verified = archive::verify(source, &archive, &private)?;
    install(source, verified, vendor)?;
    Ok(Outcome::Unpacked)
}

/// Unpacks a verified archive beside `vendor/<name>`, and puts it in its
/// place only when its tree is the pinned one.
fn install(source: &Source, verified: Verified, vendor: &Path) -> Result<(), VendorError> {
    let staging = vendor.join(format!(".unpacking-{}", source.name));
    remove_folder(&staging)?;
    fs::create_dir_all(&staging).map_err(|error| VendorError::io("create", &staging, &error))?;
    verified.unpack(source, &staging)?;
    let manifest = tree::Manifest::of(&staging).map_err(|error| VendorError::Tree {
        source: source.name.clone(),
        error,
    })?;
    if manifest.sha256() != source.tree_sha256 {
        return Err(VendorError::TreeChecksum(Mismatch {
            source: source.name.clone(),
            expected: source.tree_sha256.clone(),
            actual: manifest.sha256(),
        }));
    }
    let recorded = manifest_path(source, vendor);
    archive::remove_file(&recorded)?;
    let target = vendor.join(&source.name);
    remove_folder(&target)?;
    fs::rename(&staging, &target).map_err(|error| VendorError::io("rename", &staging, &error))?;
    fs::write(&recorded, manifest.text()).map_err(|error| VendorError::io("write", &recorded, &error))
}

/// Where the manifest of the tree `vendor/<name>` is recorded.
pub fn manifest_path(source: &Source, vendor: &Path) -> PathBuf {
    vendor.join(format!("{}.manifest", source.name))
}

/// Whether the tree and its recorded manifest are both the pinned ones.
fn is_current(source: &Source, vendor: &Path) -> bool {
    let folder = vendor.join(&source.name);
    let recorded = manifest_path(source, vendor);
    let is_recorded = fs::read(&recorded).is_ok_and(|text| hex(&Sha256::digest(text)) == source.tree_sha256);
    is_recorded && tree::check(&folder, &recorded, &source.tree_sha256).is_ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn remove_folder(folder: &Path) -> Result<(), VendorError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(VendorError::io("remove", folder, &error))
        }
        _ => Ok(()),
    }
}
