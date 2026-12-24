use xtask::version::{check_version, release_check};

#[test]
fn a_tag_that_names_the_version_passes() {
    assert_eq!(release_check("v0.1.0", "0.1.0"), Ok(()));
    assert_eq!(release_check("v0.1.0-rc.1", "0.1.0-rc.1"), Ok(()));
}

#[test]
fn a_tag_that_names_another_version_fails() {
    let error = release_check("v0.2.0", "0.1.0").expect_err("mismatched");
    assert!(error.contains("v0.2.0") && error.contains("v0.1.0"), "{error}");
}

#[test]
fn a_tag_without_the_v_fails() {
    assert!(release_check("0.1.0", "0.1.0").is_err());
}

#[test]
fn a_tag_for_the_dev_version_of_a_release_fails() {
    assert!(release_check("v0.1.0", "0.1.0-dev").is_err());
}

#[test]
fn a_plain_version_fails_the_check() {
    assert!(check_version("0.1.0").is_err());
}

#[test]
fn a_dev_version_passes_the_check() {
    assert_eq!(check_version("0.1.0-dev"), Ok(()));
    assert_eq!(check_version("0.1.1-dev"), Ok(()));
}

#[test]
fn build_metadata_is_not_a_pre_release() {
    assert!(check_version("0.1.0+build-5").is_err());
}
