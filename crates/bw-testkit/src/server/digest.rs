use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http::{HeaderName, HeaderValue};
use md5::Md5;
use sha2::{Digest, Sha256};

/// A digest field a resource's responses carry, all SHA-256 but
/// `Content-MD5`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestField {
    /// `Repr-Digest` (RFC 9530): the whole body, on every response.
    ReprDigest,
    /// The obsolete `Digest` (RFC 3230): the whole body, on every response.
    Digest,
    /// `Content-Digest` (RFC 9530): the bytes of this response.
    ContentDigest,
    /// The obsolete `Content-MD5`: the bytes of this response.
    ContentMd5,
}

/// Stands in for the bytes a response with a wrong content digest sent.
pub(super) const WRONG_CONTENT: &[u8] = b"not what was sent";

impl DigestField {
    /// The field for a response whose resource is `whole` and whose content is `content`.
    pub(super) fn header(self, whole: &[u8], content: &[u8]) -> (HeaderName, HeaderValue) {
        let (name, value) = match self {
            Self::ReprDigest => ("repr-digest", format!("sha-256=:{}:", sha256(whole))),
            Self::Digest => ("digest", format!("SHA-256={}", sha256(whole))),
            Self::ContentDigest => ("content-digest", format!("sha-256=:{}:", sha256(content))),
            Self::ContentMd5 => ("content-md5", STANDARD.encode(Md5::digest(content))),
        };
        let value = HeaderValue::from_str(&value).expect("base64 is a valid header value");
        (HeaderName::from_static(name), value)
    }
}

fn sha256(bytes: &[u8]) -> String {
    STANDARD.encode(Sha256::digest(bytes))
}
