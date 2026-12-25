use super::hello::{CAPTURE, SESSION, matched, same_secret};

#[test]
fn a_token_equal_to_both_is_granted_as_the_capture_token() {
    assert_eq!(matched(true, true), Some(&CAPTURE));
    assert_eq!(matched(false, true), Some(&SESSION));
    assert_eq!(matched(false, false), None);
}

#[test]
fn only_an_identical_token_is_the_same_secret() {
    assert!(same_secret(b"t0ken-s3cret", b"t0ken-s3cret"));
    assert!(!same_secret(b"t0ken-s3creT", b"t0ken-s3cret"));
    assert!(!same_secret(b"t0ken", b"t0ken-s3cret"));
    assert!(!same_secret(b"t0ken-s3cret-", b"t0ken-s3cret"));
    assert!(!same_secret(b"", b"t0ken-s3cret"));
}
