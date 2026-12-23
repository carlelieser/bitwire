//! Fetches the pinned C++ sources of the torrent adapter (ADR-0007
//! addendum). Each archive is checked against its pin before a byte of it
//! is unpacked, only the folders it is pinned for are unpacked, and
//! nothing in it is run.

mod archive;
mod error;
mod fetch;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub use archive::{Verified, verify};
pub use error::VendorError;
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
    Ok(pins.source)
}

fn is_plain_name(name: &str) -> bool {
    let is_allowed = |character: char| character.is_ascii_alphanumeric() || character == '-';
    !name.is_empty() && name.chars().all(is_allowed)
}

/// Unpacks `source` into `vendor/<name>` from `origin`, unless the pinned
/// archive already is; records its sum in `vendor/<name>.sha256` last.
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
    let stamp = stamp_path(source, vendor);
    fs::write(&stamp, format!("{}\n", source.sha256))
        .map_err(|error| VendorError::io("write", &stamp, &error))?;
    Ok(Outcome::Unpacked)
}

/// Unpacks a verified archive beside `vendor/<name>`, and puts it in its
/// place once every entry is out.
fn install(source: &Source, verified: Verified, vendor: &Path) -> Result<(), VendorError> {
    let staging = vendor.join(format!(".unpacking-{}", source.name));
    remove_folder(&staging)?;
    fs::create_dir_all(&staging).map_err(|error| VendorError::io("create", &staging, &error))?;
    verified.unpack(source, &staging)?;
    archive::remove_file(&stamp_path(source, vendor))?;
    let target = vendor.join(&source.name);
    remove_folder(&target)?;
    fs::rename(&staging, &target).map_err(|error| VendorError::io("rename", &staging, &error))
}

fn remove_folder(folder: &Path) -> Result<(), VendorError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(VendorError::io("remove", folder, &error))
        }
        _ => Ok(()),
    }
}

/// Where the sum of the archive `vendor/<name>` came from is recorded.
pub fn stamp_path(source: &Source, vendor: &Path) -> PathBuf {
    vendor.join(format!("{}.sha256", source.name))
}

fn is_current(source: &Source, vendor: &Path) -> bool {
    let recorded = fs::read_to_string(stamp_path(source, vendor)).unwrap_or_default();
    recorded.trim() == source.sha256 && vendor.join(&source.name).is_dir()
}
