#[derive(Clone, Copy, Debug)]
pub struct QaFeature {
    pub name: &'static str,
    pub manifest: &'static str,
    pub source_patterns: &'static [&'static str],
    pub binary_markers: &'static [&'static str],
}

/// A crate's `test-support` lets tests reach what a release must not, such as
/// `EngineConfig::for_home`; it adds no text a binary would show.
pub const QA_FEATURES: &[QaFeature] = &[
    QaFeature {
        name: "qa-webdriver",
        manifest: "apps/desktop/Cargo.toml",
        source_patterns: &["qa-webdriver"],
        binary_markers: &[
            "tauri-plugin-wdio-webdriver",
            "tauri-plugin-webdriver is ready",
            "/wdio/eval",
        ],
    },
    test_support("crates/bw-engine/Cargo.toml"),
    test_support("crates/bw-adapter-http/Cargo.toml"),
    test_support("crates/bw-adapter-torrent/Cargo.toml"),
    test_support("crates/bw-private/Cargo.toml"),
];

const fn test_support(manifest: &'static str) -> QaFeature {
    QaFeature {
        name: "test-support",
        manifest,
        source_patterns: &["test-support"],
        binary_markers: &[],
    }
}
