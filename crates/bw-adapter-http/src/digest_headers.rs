//! Digest fields of a response (RFC 9530).

use base64::Engine;
use base64::alphabet::STANDARD as ALPHABET;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};

/// Byte sequences as RFC 8941 §4.2.7 asks parsers to read them: padding
/// and non-zero pad bits are allowed, not required.
const BYTE_SEQUENCE: GeneralPurpose = GeneralPurpose::new(
    &ALPHABET,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// Whole-file digests from `Repr-Digest: sha-256=:<base64>:, ...` (RFC 9530).
pub(crate) fn repr_digests(value: &str) -> Vec<Checksum> {
    value.split(',').filter_map(repr_digest).collect()
}

/// One dictionary member (RFC 8941 §3.2); its parameters, which RFC 9530
/// gives no meaning, are ignored.
fn repr_digest(member: &str) -> Option<Checksum> {
    let (name, value) = member.trim().split_once('=')?;
    let item = value.split(';').next()?.trim();
    let encoded = item.strip_prefix(':')?.strip_suffix(':')?;
    let bytes = BYTE_SEQUENCE.decode(encoded).ok()?;
    let algorithm = Algorithm::from_name(name.trim());
    let has_right_length = algorithm.digest_len().is_none_or(|length| length == bytes.len());
    has_right_length.then(|| Checksum {
        algorithm,
        expected: Digest::from_bytes(bytes),
        scope: ChecksumScope::WholeFile,
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};

    #[test]
    fn repr_digest_ignores_parameters() {
        let sha256 = STANDARD.encode([7u8; 32]);
        let digests = repr_digests(&format!("sha-256=:{sha256}:;origin=cdn, sha-512=:AAAA:;a;b=?1"));
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].expected.as_bytes(), [7u8; 32]);
    }

    #[test]
    fn repr_digest_reads_base64_without_padding() {
        let sha256 = STANDARD_NO_PAD.encode([7u8; 32]);
        assert!(!sha256.ends_with('='), "the test needs a digest that pads");
        let digests = repr_digests(&format!("sha-256=:{sha256}:"));
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].expected.as_bytes(), [7u8; 32]);
    }

    #[test]
    fn repr_digest_skips_a_digest_of_the_wrong_length() {
        let sha256 = STANDARD.encode([7u8; 32]);
        let value = format!("sha-256=:{sha256}:, sha-512=:AAAA:");
        let digests = repr_digests(&value);
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].algorithm, Algorithm::Sha256);
    }
}
