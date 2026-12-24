//! Digest fields of a response (ARCHITECTURE §7.6). `Repr-Digest` (RFC
//! 9530) and the obsolete `Digest` (RFC 3230, an instance digest) cover the
//! whole file, whatever part a response carries. `Content-Digest` (RFC 9530)
//! and the obsolete `Content-MD5` (RFC 1864, RFC 2616 §14.15) cover the
//! content of one response: on a `206`, its range. An obsolete field is read
//! only when its replacement is absent.

use base64::Engine;
use http::HeaderMap;

use bw_core::checksum::{self, Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest, MAX_CHECKSUMS};

/// The obsolete fields' base64 is read as byte sequences are.
use crate::dictionary::{self, BYTE_SEQUENCE};

/// Names the digest registries (RFC 3230, RFC 9530) give algorithms that
/// `Algorithm::from_name` does not read as built-in. `id-` digests are of
/// the identity coding, which every request asks for.
const REGISTERED: [(&str, Algorithm); 3] = [
    ("sha", Algorithm::Sha1),
    ("id-sha-256", Algorithm::Sha256),
    ("id-sha-512", Algorithm::Sha512),
];

/// The obsolete `Digest` also registers checksums such as `UNIXsum` that
/// are not base64; only these names are read from it.
const OBSOLETE_NAMES: [&str; 6] = ["md5", "sha", "sha-256", "sha-512", "id-sha-256", "id-sha-512"];

/// Whole-file checksums: `Repr-Digest`, else `Digest`.
pub(crate) fn whole_file(headers: &HeaderMap) -> Vec<Checksum> {
    let digests = match joined(headers, "repr-digest") {
        Some(value) => dictionary(&value),
        None => joined(headers, "digest").map_or_else(Vec::new, |value| obsolete_digest(&value)),
    };
    digests
        .into_iter()
        .take(MAX_CHECKSUMS)
        .map(whole_file_checksum)
        .collect()
}

/// Digests of this response's content: `Content-Digest`, else `Content-MD5`.
pub(crate) fn of_content(headers: &HeaderMap) -> Vec<(Algorithm, Digest)> {
    match joined(headers, "content-digest") {
        Some(value) => dictionary(&value),
        None => joined(headers, "content-md5")
            .and_then(|value| sized(Algorithm::Md5, value.trim()))
            .into_iter()
            .collect(),
    }
}

/// Every line of field `name`, joined as one list (RFC 9110 §5.3).
fn joined(headers: &HeaderMap, name: &str) -> Option<String> {
    let lines: Vec<&str> = headers
        .get_all(name)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    (!lines.is_empty()).then(|| lines.join(","))
}

/// The byte sequences of a structured-field dictionary (RFC 8941 §3.2),
/// as `Repr-Digest` and `Content-Digest` send it; none when it is not one.
/// Each member's parameters, which RFC 9530 gives no meaning, are ignored.
fn dictionary(value: &str) -> Vec<(Algorithm, Digest)> {
    let members = dictionary::parse(value).unwrap_or_default();
    let digest = |(name, bytes): (String, Option<Vec<u8>>)| sized_bytes(algorithm(&name), bytes?);
    members.into_iter().filter_map(digest).collect()
}

/// `Digest: SHA-256=<base64>, MD5=<base64>` (RFC 3230 §4.3.2).
fn obsolete_digest(value: &str) -> Vec<(Algorithm, Digest)> {
    let member = |member: &str| {
        let (name, encoded) = member.trim().split_once('=')?;
        let name = name.trim().to_ascii_lowercase();
        OBSOLETE_NAMES
            .contains(&name.as_str())
            .then(|| sized(algorithm(&name), encoded.trim()))?
    };
    value.split(',').filter_map(member).collect()
}

fn algorithm(name: &str) -> Algorithm {
    let name = name.trim().to_ascii_lowercase();
    let registered = REGISTERED.iter().find(|(known, _)| *known == name);
    registered.map_or_else(|| Algorithm::from_name(&name), |(_, algorithm)| algorithm.clone())
}

/// The digest `encoded` holds, if it is as long as the algorithm's.
fn sized(algorithm: Algorithm, encoded: &str) -> Option<(Algorithm, Digest)> {
    sized_bytes(algorithm, BYTE_SEQUENCE.decode(encoded).ok()?)
}

/// `bytes` as a digest, if they fit the algorithm and the bounds.
fn sized_bytes(algorithm: Algorithm, bytes: Vec<u8>) -> Option<(Algorithm, Digest)> {
    checksum::fits(&algorithm, bytes.len()).then(|| (algorithm, Digest::from_bytes(bytes)))
}

fn whole_file_checksum((algorithm, expected): (Algorithm, Digest)) -> Checksum {
    Checksum {
        algorithm,
        expected,
        scope: ChecksumScope::WholeFile,
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
    use bw_core::checksum::{MAX_ALGORITHM_NAME_BYTES, MAX_DIGEST_BYTES};
    use http::HeaderValue;

    fn headers(fields: &[(&'static str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in fields {
            headers.append(*name, HeaderValue::from_str(value).expect("header value"));
        }
        headers
    }

    fn repr_digests(value: &str) -> Vec<Checksum> {
        whole_file(&headers(&[("repr-digest", value)]))
    }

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

    #[test]
    fn the_obsolete_digest_field_is_read_without_repr_digest() {
        let sha256 = STANDARD.encode([7u8; 32]);
        let md5 = STANDARD.encode([1u8; 16]);
        let value = format!("SHA-256={sha256},MD5={md5}, UNIXsum=30637");
        let digests = whole_file(&headers(&[("digest", &value)]));
        let algorithms: Vec<_> = digests
            .iter()
            .map(|checksum| checksum.algorithm.clone())
            .collect();
        assert_eq!(algorithms, [Algorithm::Sha256, Algorithm::Md5]);
        assert_eq!(digests[0].expected.as_bytes(), [7u8; 32]);
    }

    #[test]
    fn repr_digest_wins_over_the_obsolete_digest_field() {
        let right = STANDARD.encode([7u8; 32]);
        let other = STANDARD.encode([9u8; 32]);
        let fields = [
            ("digest", format!("sha-256={other}")),
            ("repr-digest", format!("sha-256=:{right}:")),
        ];
        let fields: Vec<(&'static str, &str)> = fields
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let digests = whole_file(&headers(&fields));
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].expected.as_bytes(), [7u8; 32]);
    }

    #[test]
    fn identity_digests_and_sha_name_their_built_in_algorithms() {
        let sha1 = STANDARD.encode([2u8; 20]);
        let sha512 = STANDARD.encode([3u8; 64]);
        let value = format!("SHA={sha1}, id-sha-512={sha512}");
        let digests = whole_file(&headers(&[("digest", &value)]));
        let algorithms: Vec<_> = digests
            .iter()
            .map(|checksum| checksum.algorithm.clone())
            .collect();
        assert_eq!(algorithms, [Algorithm::Sha1, Algorithm::Sha512]);
    }

    #[test]
    fn content_digest_is_read_across_field_lines() {
        let sha256 = STANDARD.encode([4u8; 32]);
        let sha512 = STANDARD.encode([5u8; 64]);
        let first = format!("sha-256=:{sha256}:");
        let second = format!("sha-512=:{sha512}:");
        let digests = of_content(&headers(&[
            ("content-digest", &first),
            ("content-digest", &second),
        ]));
        let algorithms: Vec<_> = digests.iter().map(|(algorithm, _)| algorithm.clone()).collect();
        assert_eq!(algorithms, [Algorithm::Sha256, Algorithm::Sha512]);
    }

    #[test]
    fn a_dictionary_that_does_not_parse_is_ignored_whole() {
        let sha256 = STANDARD.encode([7u8; 32]);
        for broken in [
            format!("sha-256=:{sha256}:, sha-512=:AAAA"),
            format!("sha-256=:{sha256}:,"),
            format!("SHA-256=:{sha256}:"),
            format!("sha-256=:{sha256}: sha-512=:AAAA:"),
        ] {
            assert_eq!(repr_digests(&broken), [], "{broken}");
        }
    }

    #[test]
    fn of_duplicate_keys_the_last_counts() {
        let first = STANDARD.encode([1u8; 32]);
        let last = STANDARD.encode([2u8; 32]);
        let value = format!("sha-256=:{first}:, sha-512=?1, sha-256=:{last}:");
        let digests = repr_digests(&value);
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].expected.as_bytes(), [2u8; 32]);
    }

    #[test]
    fn members_that_are_not_byte_sequences_are_skipped() {
        let sha256 = STANDARD.encode([7u8; 32]);
        let value = format!("md5=(:AAAA: 1);a=\"b\", sha=?0, x=1.5, sha-256=:{sha256}:;t=tok/en");
        let digests = repr_digests(&value);
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].algorithm, Algorithm::Sha256);
    }

    #[test]
    fn content_md5_is_read_only_without_content_digest() {
        let md5 = STANDARD.encode([6u8; 16]);
        let alone = of_content(&headers(&[("content-md5", &md5)]));
        assert_eq!(alone, [(Algorithm::Md5, Digest::from_bytes(vec![6u8; 16]))]);

        let sha256 = STANDARD.encode([4u8; 32]);
        let both = of_content(&headers(&[
            ("content-md5", &md5),
            ("content-digest", &format!("sha-256=:{sha256}:")),
        ]));
        assert_eq!(both, [(Algorithm::Sha256, Digest::from_bytes(vec![4u8; 32]))]);
    }

    #[test]
    fn a_digest_or_name_past_its_bound_is_skipped_and_at_most_the_bound_are_kept() {
        let longest = STANDARD.encode([1u8; MAX_DIGEST_BYTES]);
        let longer = STANDARD.encode([1u8; MAX_DIGEST_BYTES + 1]);
        let long_name = "x".repeat(MAX_ALGORITHM_NAME_BYTES + 1);
        let bounded = repr_digests(&format!(
            "xxh=:{longest}:, yyh=:{longer}:, {long_name}=:{longest}:"
        ));
        let many: Vec<String> = (0..=MAX_CHECKSUMS)
            .map(|index| format!("h{index}=:{longest}:"))
            .collect();

        let names: Vec<_> = bounded
            .iter()
            .map(|checksum| checksum.algorithm.name().to_owned())
            .collect();
        assert_eq!(names, ["xxh"]);
        assert_eq!(repr_digests(&many.join(", ")).len(), MAX_CHECKSUMS);
    }
}
