use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest, with_found};
use bw_core::time::Timestamp;
use bw_core::validator::Validator;

const SHA256_OF_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

#[test]
fn strong_etag_is_preferred_for_resume() {
    let validator = Validator::for_resume(Some("\"abc\""), Some(Timestamp(10)));

    assert_eq!(validator, Some(Validator::StrongEtag("\"abc\"".into())));
}

#[test]
fn weak_etag_falls_back_to_last_modified() {
    let validator = Validator::for_resume(Some("W/\"abc\""), Some(Timestamp(10)));

    assert_eq!(validator, Some(Validator::LastModified(Timestamp(10))));
}

#[test]
fn no_validator_without_strong_etag_or_date() {
    assert_eq!(Validator::for_resume(Some("W/\"abc\""), None), None);
    assert_eq!(Validator::for_resume(None, None), None);
}

#[test]
fn algorithm_names_ignore_case_and_built_in_names_ignore_dashes() {
    assert_eq!(Algorithm::from_name("SHA-256"), Algorithm::Sha256);
    assert_eq!(Algorithm::from_name("blake3"), Algorithm::Blake3);
    assert_eq!(
        Algorithm::from_name("XXH-128"),
        Algorithm::Other("xxh-128".into())
    );
    assert_eq!(Algorithm::from_name("xxh-128").name(), "xxh-128");
    assert_eq!(Algorithm::Sha512.name(), "sha512");
}

#[test]
fn md5_and_sha1_are_weak() {
    assert!(Algorithm::Md5.is_weak());
    assert!(Algorithm::Sha1.is_weak());
    assert!(!Algorithm::Sha256.is_weak());
}

#[test]
fn whole_file_checksum_accepts_a_digest_of_the_right_length() {
    let checksum = Checksum::whole_file(Algorithm::Sha256, SHA256_OF_EMPTY, ChecksumOrigin::User)
        .expect("valid SHA-256");

    assert_eq!(checksum.expected.to_hex(), SHA256_OF_EMPTY);
    assert_eq!(checksum.scope, ChecksumScope::WholeFile);
    assert_eq!(checksum.verified_at, None);
}

#[test]
fn whole_file_checksum_rejects_a_digest_of_the_wrong_length() {
    let error = Checksum::whole_file(Algorithm::Sha512, SHA256_OF_EMPTY, ChecksumOrigin::User).unwrap_err();

    assert_eq!(error.algorithm, Algorithm::Sha512);
}

#[test]
fn plugin_algorithm_digests_have_no_fixed_length() {
    let checksum = Checksum::whole_file(Algorithm::from_name("xxh3"), "00ff", ChecksumOrigin::Plugin);

    assert!(checksum.is_ok());
}

#[test]
fn hex_parsing_accepts_uppercase_and_rejects_signs_and_odd_lengths() {
    assert_eq!(
        Digest::from_hex("00FF").map(|digest| digest.to_hex()),
        Some("00ff".into())
    );
    assert_eq!(Digest::from_hex("+f"), None);
    assert_eq!(Digest::from_hex("abc"), None);
    assert_eq!(Digest::from_hex("zz"), None);
}

#[test]
fn a_bare_digest_is_named_by_its_length() {
    let cases = [
        (32, Algorithm::Md5),
        (40, Algorithm::Sha1),
        (64, Algorithm::Sha256),
        (128, Algorithm::Sha512),
    ];
    for (digits, algorithm) in cases {
        let checksum = Checksum::from_text(&"a".repeat(digits), ChecksumOrigin::User).expect("recognized");

        assert_eq!(checksum.algorithm, algorithm, "{digits} digits");
    }
}

#[test]
fn a_prefix_names_the_algorithm_including_blake3_and_plugin_ones() {
    let blake3 = Checksum::from_text(&format!("BLAKE3:{}", "0".repeat(64)), ChecksumOrigin::User);
    let plugin = Checksum::from_text(" xxh3:00ff ", ChecksumOrigin::User);

    assert_eq!(blake3.map(|checksum| checksum.algorithm), Ok(Algorithm::Blake3));
    assert_eq!(
        plugin.map(|checksum| checksum.algorithm),
        Ok(Algorithm::Other("xxh3".into()))
    );
}

#[test]
fn unrecognized_checksum_text_is_refused() {
    let refused = [
        "",
        "abc",
        &"a".repeat(50),
        &format!("sha256:{}", "a".repeat(40)),
        "sha256:",
        "xxh3:",
        "12:ab",
        &format!("sha 256:{}", "a".repeat(64)),
    ];
    for text in refused {
        assert!(
            Checksum::from_text(text, ChecksumOrigin::User).is_err(),
            "{text:?}"
        );
    }
}

#[test]
fn a_mismatch_is_a_computed_digest_that_differs() {
    let mut checksum = Checksum::from_text(SHA256_OF_EMPTY, ChecksumOrigin::User).expect("SHA-256");
    assert!(!checksum.is_mismatch(), "not yet hashed");

    checksum.actual = Some(checksum.expected.clone());
    assert!(!checksum.is_mismatch());

    checksum.actual = Some(Digest::from_bytes(vec![0; 32]));
    assert!(checksum.is_mismatch());
}

#[test]
fn digests_found_again_keep_what_verifying_them_found() {
    let mut header = Checksum::from_text(SHA256_OF_EMPTY, ChecksumOrigin::Header).expect("SHA-256");
    let user = Checksum::from_text(&"b".repeat(40), ChecksumOrigin::User).expect("SHA-1");
    let stale = Checksum::from_text(&"c".repeat(32), ChecksumOrigin::Header).expect("MD5");
    header.verified_at = Some(Timestamp(5));
    let existing = [user.clone(), header.clone(), stale];
    let probed = Checksum {
        verified_at: None,
        ..header.clone()
    };

    let merged = with_found(&existing, &[probed], ChecksumOrigin::Header);

    assert_eq!(merged, vec![user, header], "the user's stays, the stale one goes");
}

#[test]
fn origins_have_stable_names() {
    for origin in ChecksumOrigin::ALL {
        assert_eq!(ChecksumOrigin::from_name(origin.name()), Some(origin));
    }
    assert_eq!(ChecksumOrigin::Sidecar.name(), "sidecar");
}
