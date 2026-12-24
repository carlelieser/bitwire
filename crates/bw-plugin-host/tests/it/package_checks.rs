//! Checks a package passes as it is read: who may claim an id, and the
//! limits of single files (PLUGINS §3, §3.1).

use bw_plugin_host::manifest::ManifestErrorKind;
use bw_plugin_host::package::{MAX_ICON_BYTES, Origin, Package, PackageErrorKind, Target};

use crate::support::{self, RESOLVER_MANIFEST, bwx, component};

fn with_manifest(manifest: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let wasm = component("resolver-plugin");
    let mut files: Vec<(&str, &[u8])> = vec![
        ("bitwire-plugin.toml", manifest.as_bytes()),
        ("plugin.wasm", &wasm),
    ];
    files.extend_from_slice(extra);
    bwx(&files)
}

#[test]
fn a_sideloaded_package_may_not_claim_the_reserved_namespace() {
    let reserved = RESOLVER_MANIFEST.replace("dev.example.releases", "bitwire.releases");
    let archive = with_manifest(&reserved, &[]);
    let error = support::read(&archive).expect_err("refused");
    assert_eq!(
        error.kind,
        PackageErrorKind::Manifest(ManifestErrorKind::ReservedId)
    );
    let first_party = Target {
        origin: Origin::FirstParty,
        ..support::target()
    };
    Package::read(&archive, &first_party).expect("a first-party package may");
}

#[test]
fn the_manifest_is_inflated_no_further_than_its_limit() {
    let padded = format!("{RESOLVER_MANIFEST}\n#{}", " ".repeat(64 * 1024));
    let error = support::read(&with_manifest(&padded, &[])).expect_err("refused");
    assert_eq!(error.kind, PackageErrorKind::FileTooLarge);
    assert!(error.reason.contains("bitwire-plugin.toml"), "{}", error.reason);
}

#[test]
fn the_icon_is_bounded() {
    let icon = vec![b' '; MAX_ICON_BYTES];
    support::read(&with_manifest(RESOLVER_MANIFEST, &[("icon.svg", &icon)])).expect("at the limit");
    let icon = vec![b' '; MAX_ICON_BYTES + 1];
    let error =
        support::read(&with_manifest(RESOLVER_MANIFEST, &[("icon.svg", &icon)])).expect_err("refused");
    assert_eq!(error.kind, PackageErrorKind::FileTooLarge);
}

#[test]
fn locale_tags_are_unique_ignoring_case() {
    let twice: [(&str, &[u8]); 2] = [("locales/en-US.ftl", b"a = A"), ("locales/en-us.ftl", b"a = B")];
    let error = support::read(&with_manifest(RESOLVER_MANIFEST, &twice)).expect_err("refused");
    assert_eq!(error.kind, PackageErrorKind::DuplicateFile);
}

fn needing(min_engine: &str) -> Vec<u8> {
    let manifest = RESOLVER_MANIFEST.replace(
        "min-engine = \"0.0.0\"",
        &format!("min-engine = \"{min_engine}\""),
    );
    with_manifest(&manifest, &[])
}

fn engine(version: &str) -> Target {
    Target {
        engine: version.parse().expect("a version"),
        ..support::target()
    }
}

fn accepts(engine_version: &str, min_engine: &str) -> bool {
    Package::read(&needing(min_engine), &engine(engine_version)).is_ok()
}

#[test]
fn a_dev_engine_takes_the_plugins_its_release_takes() {
    assert!(accepts("0.1.0-dev", "0.1.0"));
    assert!(!accepts("0.1.0-dev", "0.1.1"));
    assert!(!accepts("0.1.0-dev", "0.2.0-dev"));
}

#[test]
fn an_rc_engine_takes_the_plugins_its_release_takes() {
    assert!(accepts("0.1.0-rc.1", "0.1.0"));
}

#[test]
fn a_pre_release_min_engine_is_compared_by_its_numbers() {
    assert!(accepts("0.1.0", "0.1.0-rc.1"));
    assert!(accepts("0.1.0-dev", "0.1.0-rc.1"));
    assert!(!accepts("0.1.0", "0.1.1-rc.1"));
}
