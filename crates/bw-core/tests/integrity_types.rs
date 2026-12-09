use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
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
fn algorithm_names_ignore_case_and_dashes() {
    assert_eq!(Algorithm::from_name("SHA-256"), Algorithm::Sha256);
    assert_eq!(Algorithm::from_name("blake3"), Algorithm::Blake3);
    assert_eq!(Algorithm::from_name("XXH-3"), Algorithm::Other("xxh3".into()));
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
