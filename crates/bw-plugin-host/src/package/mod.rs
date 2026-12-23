//! `<id>-<version>.bwx` packages (PLUGINS §3): a zip holding the manifest,
//! the component, and optional icon, locales, docs, and signature.

mod archive;
mod central;
mod digest;
mod error;
mod exports;

use semver::Version;

use self::archive::Entry;
pub use self::digest::PackageDigest;
pub use self::error::{PackageError, PackageErrorKind};
use crate::manifest::Manifest;
use crate::wit::API_VERSION;

/// The largest archive (PLUGINS §3).
pub const MAX_ARCHIVE_BYTES: usize = 32 << 20;
/// The most bytes all files of a package may unpack to together.
pub const MAX_UNPACKED_BYTES: usize = 64 << 20;
/// The most files a package may hold.
pub const MAX_FILES: usize = 256;

pub(crate) const MANIFEST: &str = "bitwire-plugin.toml";
pub(crate) const COMPONENT: &str = "plugin.wasm";
pub(crate) const SIGNATURE: &str = "signature.sigstore.json";

/// A package whose layout, manifest, and component exports checked out.
#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    /// `bitwire-plugin.toml` as the package has it.
    pub manifest_text: String,
    pub component: Vec<u8>,
    pub digest: PackageDigest,
    /// The Sigstore bundle, when the package carries one. A sideloaded
    /// package is unverified whether or not it has one (PLUGINS §9.2).
    pub signature: Option<Vec<u8>>,
    pub icon: Option<Vec<u8>>,
    /// Fluent files by locale tag.
    pub locales: Vec<(String, String)>,
}

impl Package {
    /// Reads a package from the bytes of its archive.
    pub fn read(archive: &[u8]) -> Result<Self, PackageError> {
        if archive.len() > MAX_ARCHIVE_BYTES {
            let reason = format!("the archive is larger than {MAX_ARCHIVE_BYTES} bytes");
            return Err(PackageError::new(PackageErrorKind::TooLarge, reason));
        }
        let mut entries = archive::unpack(archive)?;
        let digest = PackageDigest::of(&entries);
        let text = take(&mut entries, MANIFEST).ok_or_else(|| {
            PackageError::new(PackageErrorKind::MissingManifest, "it has no bitwire-plugin.toml")
        })?;
        let manifest_text = utf8(MANIFEST, text)?;
        let manifest = Manifest::parse(&manifest_text)?;
        let component = take(&mut entries, COMPONENT)
            .ok_or_else(|| PackageError::new(PackageErrorKind::MissingComponent, "it has no plugin.wasm"))?;
        let names = exports::exports(&component)?;
        exports::check_covers(&manifest, &names)?;
        Ok(Self {
            manifest,
            manifest_text,
            component,
            digest,
            signature: take(&mut entries, SIGNATURE),
            icon: take(&mut entries, "icon.svg"),
            locales: locales(entries)?,
        })
    }

    /// Refuses a package this engine may not install or run: one built for
    /// another `bitwire:plugin` version, or one needing a newer engine.
    pub fn check_compatible(&self, engine: &Version) -> Result<(), PackageError> {
        let info = &self.manifest.plugin;
        if info.api.to_string() != API_VERSION {
            let reason = format!(
                "it targets bitwire:plugin@{}; this engine runs {API_VERSION}",
                info.api
            );
            return Err(PackageError::new(PackageErrorKind::ApiMismatch, reason));
        }
        if info.min_engine > *engine {
            let reason = format!("it needs engine {} or newer; this is {engine}", info.min_engine);
            return Err(PackageError::new(PackageErrorKind::EngineTooOld, reason));
        }
        Ok(())
    }
}

fn take(entries: &mut Vec<Entry>, path: &str) -> Option<Vec<u8>> {
    let index = entries.iter().position(|entry| entry.path == path)?;
    Some(entries.swap_remove(index).bytes)
}

fn utf8(path: &str, bytes: Vec<u8>) -> Result<String, PackageError> {
    String::from_utf8(bytes)
        .map_err(|_| PackageError::new(PackageErrorKind::NotText, format!("{path} is not UTF-8")))
}

fn locales(entries: Vec<Entry>) -> Result<Vec<(String, String)>, PackageError> {
    let mut locales = Vec::new();
    for entry in entries {
        let Some(tag) = entry
            .path
            .strip_prefix("locales/")
            .and_then(|rest| rest.strip_suffix(".ftl"))
        else {
            continue;
        };
        let tag = tag.to_owned();
        locales.push((tag, utf8(&entry.path, entry.bytes)?));
    }
    locales.sort();
    Ok(locales)
}
