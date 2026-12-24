use xtask::msi::{msi_version, wix_config};

fn mapped(version: &str) -> Option<String> {
    msi_version(version).expect("a mappable version")
}

#[test]
fn a_plain_version_keeps_its_own() {
    assert_eq!(mapped("0.1.0"), None);
    assert_eq!(wix_config("0.1.0").as_deref(), Ok("{}"));
}

#[test]
fn an_rc_takes_its_number_as_the_fourth_field() {
    assert_eq!(mapped("0.1.0-rc.1").as_deref(), Some("0.1.0.1"));
    assert_eq!(mapped("1.12.3-rc.20").as_deref(), Some("1.12.3.20"));
}

#[test]
fn a_dev_version_takes_zero_as_the_fourth_field() {
    assert_eq!(mapped("0.1.0-dev").as_deref(), Some("0.1.0.0"));
    assert_eq!(mapped("0.1.1-dev").as_deref(), Some("0.1.1.0"));
}

#[test]
fn build_metadata_is_left_out() {
    assert_eq!(mapped("0.1.0-rc.2+abc").as_deref(), Some("0.1.0.2"));
    assert_eq!(mapped("0.1.0+abc"), None);
}

#[test]
fn another_pre_release_has_no_mapping() {
    assert!(msi_version("0.1.0-beta.1").is_err());
    assert!(msi_version("0.1.0-rc.").is_err());
    assert!(msi_version("0.1.0-rc.x").is_err());
}

#[test]
fn the_config_sets_the_wix_version() {
    assert_eq!(
        wix_config("0.1.0-rc.1").as_deref(),
        Ok(r#"{"bundle":{"windows":{"wix":{"version":"0.1.0.1"}}}}"#)
    );
}
