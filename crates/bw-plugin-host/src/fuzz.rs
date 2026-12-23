//! Fuzz target bodies, shared by the libFuzzer harness in `fuzz/` and the
//! stable smoke test. Each checks a property, not just the absence of panics.

use crate::manifest::{MAX_MANIFEST_BYTES, Manifest};
use crate::package::{MAX_ARCHIVE_BYTES, Package};

/// A fuzz target: takes arbitrary bytes, panics on a broken property.
pub type Target = fn(&[u8]);

/// Every target by name; the names match `fuzz/fuzz_targets/*.rs`.
pub const TARGETS: &[(&str, Target)] = &[("plugin_manifest", manifest), ("plugin_package", package)];

/// Parsing never panics, refuses what is too large, and parses the same
/// text the same way twice.
pub fn manifest(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let first = Manifest::parse(text);
    if text.len() > MAX_MANIFEST_BYTES {
        assert!(first.is_err(), "an oversized manifest was accepted");
    }
    assert_eq!(first, Manifest::parse(text), "parsing is not deterministic");
}

/// Reading never panics, refuses what is too large, and never accepts a
/// package without a component.
pub fn package(data: &[u8]) {
    let Ok(package) = Package::read(data) else {
        return;
    };
    assert!(
        data.len() <= MAX_ARCHIVE_BYTES,
        "an oversized archive was accepted"
    );
    assert!(
        !package.component.is_empty(),
        "a package without a component was accepted"
    );
}
