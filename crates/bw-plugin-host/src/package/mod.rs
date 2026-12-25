mod archive;
mod central;
pub mod code;
mod digest;
mod error;
mod exports;
mod target;

use self::archive::Entry;
pub use self::digest::PackageDigest;
pub use self::error::{PackageError, PackageErrorKind};
pub use self::target::{Origin, Target};
use crate::manifest::Manifest;

pub const MAX_ARCHIVE_BYTES: usize = 32 << 20;
pub const MAX_UNPACKED_BYTES: usize = 64 << 20;
pub const MAX_FILES: usize = 256;

pub(crate) const MANIFEST: &str = "bitwire-plugin.toml";
pub(crate) const COMPONENT: &str = "plugin.wasm";
pub(crate) const SIGNATURE: &str = "signature.sigstore.json";
pub(crate) const ICON: &str = "icon.svg";
pub const MAX_ICON_BYTES: usize = 64 << 10;

#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub manifest_text: String,
    pub component: Vec<u8>,
    pub digest: PackageDigest,
    /// A sideloaded package is unverified whether or not it has one.
    pub signature: Option<Vec<u8>>,
    pub icon: Option<Vec<u8>>,
    pub locales: Vec<(String, String)>,
}

impl Package {
    pub fn read(archive: &[u8], target: &Target) -> Result<Self, PackageError> {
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
        target.check(&manifest)?;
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
            icon: take(&mut entries, ICON),
            locales: locales(entries)?,
        })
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
    let tags: Vec<String> = locales.iter().map(|(tag, _)| tag.to_ascii_lowercase()).collect();
    if let Some(index) = (1..tags.len()).find(|index| tags[..*index].contains(&tags[*index])) {
        let reason = format!("locale {} appears twice, ignoring case", locales[index].0);
        return Err(PackageError::new(PackageErrorKind::DuplicateFile, reason));
    }
    Ok(locales)
}
