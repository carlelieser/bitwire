//! Values that tell whether a remote resource changed since bytes were fetched
//! (ARCHITECTURE §7.3).

use crate::time::Timestamp;

/// A BitTorrent info hash: SHA-1 for v1 torrents, SHA-256 for v2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InfoHash {
    V1([u8; 20]),
    V2([u8; 32]),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Validator {
    /// A strong ETag, kept exactly as the server sent it (quotes included).
    StrongEtag(String),
    LastModified(Timestamp),
    InfoHash(InfoHash),
    /// Adapter-defined; compared for equality only.
    Opaque(String),
}

impl Validator {
    /// The validator to resume with: a strong ETag, else `Last-Modified`.
    /// Weak ETags (`W/"..."`) cannot guard byte ranges and are ignored.
    pub fn for_resume(etag: Option<&str>, last_modified: Option<Timestamp>) -> Option<Self> {
        let strong_etag = etag
            .map(str::trim)
            .filter(|tag| !tag.is_empty() && !tag.starts_with("W/"));
        strong_etag
            .map(|tag| Self::StrongEtag(tag.to_owned()))
            .or(last_modified.map(Self::LastModified))
    }
}
