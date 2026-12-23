//! The pinned sources, and whether the vendored folder holds them.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
struct Pins {
    source: Vec<Pin>,
}

#[derive(Deserialize)]
pub struct Pin {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

/// The vendored sources: `BITWIRE_TORRENT_VENDOR`, else the repository's
/// `.vendor/torrent`.
pub fn vendor_folder(manifest: &Path) -> PathBuf {
    println!("cargo::rerun-if-env-changed=BITWIRE_TORRENT_VENDOR");
    match std::env::var_os("BITWIRE_TORRENT_VENDOR") {
        Some(folder) => PathBuf::from(folder),
        None => manifest.join("../../.vendor/torrent"),
    }
}

/// The pins in `vendor/sources.toml`.
pub fn load(manifest: &Path) -> Vec<Pin> {
    let path = manifest.join("vendor/sources.toml");
    println!("cargo::rerun-if-changed={}", path.display());
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let pins: Pins =
        toml::from_str(&text).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    pins.source
}

/// Fails the build unless every pinned source was unpacked into `vendor`
/// from the pinned archive, naming the command that unpacks it.
pub fn check(pins: &[Pin], vendor: &Path) {
    for pin in pins {
        let stamp = vendor.join(format!("{}.sha256", pin.name));
        println!("cargo::rerun-if-changed={}", stamp.display());
        let recorded = fs::read_to_string(&stamp).ok();
        let recorded = recorded.as_deref().map(str::trim);
        let is_folder = vendor.join(&pin.name).is_dir();
        if recorded == Some(pin.sha256.as_str()) && is_folder {
            continue;
        }
        let found = match recorded {
            Some(sum) => format!("sources unpacked from an archive with SHA-256 {sum}"),
            None => "no sources".to_owned(),
        };
        panic!(
            "the libtorrent feature compiles {} {} from {}, which has {found}. \
             Run `cargo xtask vendor-torrent` (or `cargo xtask vendor-torrent --from <folder>` \
             with the archives already downloaded) and build again.",
            pin.name,
            pin.version,
            vendor.join(&pin.name).display(),
        );
    }
}
