//! A release tree whose manifests and release files turn no feature on.

use std::fs;
use std::path::Path;

pub const MANIFEST: &str = "[package]
name = \"bitwire-desktop\"
version = \"0.1.0\"

[features]
qa-webdriver = [\"dep:tauri-plugin-wdio-webdriver\"]
";

/// A crate's manifest that defines `test-support`, off.
pub const SUPPORT_MANIFEST: &str = "[package]
name = \"bw-engine\"
version = \"0.1.0\"

[features]
test-support = []
";

/// The crates whose `test-support` no release may turn on, in the table's
/// order.
pub const SUPPORTED: [&str; 3] = [
    "crates/bw-engine/Cargo.toml",
    "crates/bw-adapter-http/Cargo.toml",
    "crates/bw-adapter-torrent/Cargo.toml",
];

/// A tree with the manifests, the shell's Tauri configs and a release
/// workflow, none of which turns a feature on.
pub fn release_tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    let files = [
        ("apps/desktop/Cargo.toml", MANIFEST),
        ("apps/desktop/tauri.conf.json", "{\n  \"build\": {}\n}\n"),
        ("apps/desktop/tauri.release.conf.json", "{}\n"),
        (
            ".github/workflows/release.yml",
            "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build\n",
        ),
        ("package.json", "{\n  \"scripts\": { \"tauri\": \"tauri\" }\n}\n"),
        (".cargo/config.toml", "[alias]\nxtask = \"run -p xtask --\"\n"),
    ];
    for (relative, text) in files {
        write(root.path(), relative, text);
    }
    for manifest in SUPPORTED {
        write(root.path(), manifest, SUPPORT_MANIFEST);
    }
    root
}

pub fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}
