//! A release tree whose manifests and release files turn no feature on.

use std::fs;
use std::path::Path;

pub const MANIFEST: &str = "[package]
name = \"bitwire-desktop\"
version = \"0.1.0\"

[features]
qa-webdriver = [\"dep:tauri-plugin-wdio-webdriver\"]
";

/// The workspace's manifest: its members, and the dependencies they share,
/// none with a feature on.
pub const ROOT_MANIFEST: &str = "[workspace]
members = [\"crates/*\", \"bins/*\", \"apps/desktop\"]

[workspace.dependencies]
bw-engine = { path = \"crates/bw-engine\" }
";

/// The manifest at `manifest`, one of [`SUPPORTED`], that defines
/// `test-support`, off; its crate is named by its folder.
pub fn support_manifest(manifest: &str) -> String {
    let name = manifest.split('/').nth(1).expect("crates/<name>/Cargo.toml");
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[features]\ntest-support = []\n")
}

/// The crates whose `test-support` no release may turn on, in the table's
/// order.
pub const SUPPORTED: [&str; 4] = [
    "crates/bw-engine/Cargo.toml",
    "crates/bw-adapter-http/Cargo.toml",
    "crates/bw-adapter-torrent/Cargo.toml",
    "crates/bw-private/Cargo.toml",
];

/// A tree with the manifests, the shell's Tauri configs and a release
/// workflow, none of which turns a feature on.
pub fn release_tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    let files = [
        ("Cargo.toml", ROOT_MANIFEST),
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
        write(root.path(), manifest, &support_manifest(manifest));
    }
    root
}

pub fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}
