use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::tree;

#[derive(Deserialize)]
struct Pins {
    source: Vec<Pin>,
}

#[derive(Deserialize)]
pub struct Pin {
    pub name: String,
    pub version: String,
    pub tree_sha256: String,
}

pub fn vendor_folder(manifest: &Path) -> PathBuf {
    println!("cargo::rerun-if-env-changed=BITWIRE_TORRENT_VENDOR");
    match std::env::var_os("BITWIRE_TORRENT_VENDOR") {
        Some(folder) => PathBuf::from(folder),
        None => manifest.join("../../.vendor/torrent"),
    }
}

pub fn load(manifest: &Path) -> Vec<Pin> {
    let path = manifest.join("vendor/sources.toml");
    println!("cargo::rerun-if-changed={}", path.display());
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let pins: Pins =
        toml::from_str(&text).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    pins.source
}

/// The trees are listed and hashed each time this runs, which is whenever a
/// file in them changes.
pub fn check(pins: &[Pin], vendor: &Path) {
    for pin in pins {
        let folder = vendor.join(&pin.name);
        let recorded = vendor.join(format!("{}.manifest", pin.name));
        println!("cargo::rerun-if-changed={}", folder.display());
        println!("cargo::rerun-if-changed={}", recorded.display());
        let Err(error) = tree::check(&folder, &recorded, &pin.tree_sha256) else {
            continue;
        };
        panic!(
            "the libtorrent feature compiles {} {} from {}, which is not the pinned tree: {error}. \
             Run `cargo xtask vendor-torrent` (or `cargo xtask vendor-torrent --from <folder>` \
             with the archives already downloaded) and build again.",
            pin.name,
            pin.version,
            folder.display(),
        );
    }
}
