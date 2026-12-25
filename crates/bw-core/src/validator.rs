use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InfoHash {
    V1([u8; 20]),
    V2([u8; 32]),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Validator {
    StrongEtag(String),
    LastModified(Timestamp),
    InfoHash(InfoHash),
    Opaque(String),
}

impl Validator {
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
