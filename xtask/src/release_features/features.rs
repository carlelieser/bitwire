//! The QA-only features, and what would show each is on.

/// A QA-only feature: the crate that defines it, what in a source file
/// would turn it on, and what in a built binary would show it is in.
#[derive(Clone, Copy, Debug)]
pub struct QaFeature {
    pub name: &'static str,
    /// The manifest that defines it, from the root.
    pub manifest: &'static str,
    pub source_patterns: &'static [&'static str],
    /// For the scan of a built release binary (A-119 Q2).
    pub binary_markers: &'static [&'static str],
}

/// Every QA-only feature.
pub const QA_FEATURES: &[QaFeature] = &[QaFeature {
    name: "qa-webdriver",
    manifest: "apps/desktop/Cargo.toml",
    source_patterns: &["qa-webdriver"],
    binary_markers: &[
        "tauri-plugin-wdio-webdriver",
        "tauri-plugin-webdriver is ready",
        "/wdio/eval",
    ],
}];
