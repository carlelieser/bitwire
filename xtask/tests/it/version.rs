use xtask::version::{check_version, release_branch, release_check};

fn on(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_tag_that_names_the_version_passes() {
    assert_eq!(
        release_check("v0.1.0", "0.1.0", &on(&["origin/release/0.1"])),
        Ok(())
    );
    assert_eq!(
        release_check("v0.1.0-rc.1", "0.1.0-rc.1", &on(&["origin/release/0.1"])),
        Ok(())
    );
}

#[test]
fn a_tag_that_names_another_version_fails() {
    let error = release_check("v0.2.0", "0.1.0", &on(&["origin/release/0.1"])).expect_err("mismatched");
    assert!(error.contains("v0.2.0") && error.contains("v0.1.0"), "{error}");
}

#[test]
fn a_tag_without_the_v_fails() {
    assert!(release_check("0.1.0", "0.1.0", &on(&["origin/release/0.1"])).is_err());
}

#[test]
fn a_tag_for_the_dev_version_of_a_release_fails() {
    assert!(release_check("v0.1.0", "0.1.0-dev", &on(&["origin/release/0.1"])).is_err());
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

#[test]
fn a_tag_whose_commit_is_not_on_its_release_branch_fails() {
    let error = release_check("v0.1.0", "0.1.0", &on(&[])).expect_err("on no branch");
    assert!(error.contains("origin/release/0.1"), "{error}");
    let elsewhere = on(&["origin/release/0.2", "origin/main"]);
    assert!(release_check("v0.1.0", "0.1.0", &elsewhere).is_err());
}

#[test]
fn a_commit_on_other_branches_too_passes_through_its_own() {
    let branches = on(&["origin/release/0.2", "origin/release/0.1"]);
    assert_eq!(release_check("v0.1.2", "0.1.2", &branches), Ok(()));
}

#[test]
fn the_release_branch_comes_from_major_and_minor() {
    assert_eq!(release_branch("0.1.0").as_deref(), Ok("origin/release/0.1"));
    assert_eq!(
        release_branch("2.13.7-rc.1").as_deref(),
        Ok("origin/release/2.13")
    );
    assert!(release_branch("1").is_err());
}
