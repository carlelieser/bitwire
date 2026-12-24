//! The check that no release build turns on the desktop shell's
//! `qa-webdriver` feature.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::release_features::{Finding, check};

const MANIFEST: &str = "[package]
name = \"bitwire-desktop\"
version = \"0.1.0\"

[features]
qa-webdriver = [\"dep:tauri-plugin-wdio-webdriver\"]
";

/// A tree with the shell's manifest, its Tauri configs and a release
/// workflow, none of which turns the feature on.
fn release_tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), "apps/desktop/Cargo.toml", MANIFEST);
    write(
        root.path(),
        "apps/desktop/tauri.conf.json",
        "{\n  \"build\": {}\n}\n",
    );
    write(root.path(), "apps/desktop/tauri.release.conf.json", "{}\n");
    write(
        root.path(),
        ".github/workflows/release.yml",
        "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build\n",
    );
    write(
        root.path(),
        "package.json",
        "{\n  \"scripts\": { \"tauri\": \"tauri\" }\n}\n",
    );
    write(
        root.path(),
        ".cargo/config.toml",
        "[alias]\nxtask = \"run -p xtask --\"\n",
    );
    root
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}

fn named(path: &str, line: usize) -> Finding {
    Finding::Named {
        path: PathBuf::from(path),
        line,
    }
}

#[test]
fn the_repository_never_turns_the_feature_on_in_a_release() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    assert_eq!(check(&root).expect("checked"), []);
}

#[test]
fn a_feature_that_is_defined_but_off_passes() {
    let root = release_tree();

    assert_eq!(check(root.path()).expect("checked"), []);
}

#[test]
fn a_tauri_config_that_names_the_feature_is_found() {
    let root = release_tree();
    let config = "{\n  \"build\": { \"features\": [\"qa-webdriver\"] }\n}\n";
    write(root.path(), "apps/desktop/tauri.release.conf.json", config);

    let found = check(root.path()).expect("checked");

    assert_eq!(found, [named("apps/desktop/tauri.release.conf.json", 2)]);
}

#[test]
fn a_workflow_that_builds_with_the_feature_is_found() {
    let root = release_tree();
    let workflow = "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build --features qa-webdriver\n";
    write(root.path(), ".github/workflows/release.yml", workflow);

    let found = check(root.path()).expect("checked");

    assert_eq!(found, [named(".github/workflows/release.yml", 4)]);
}

#[test]
fn a_script_or_alias_that_names_the_feature_is_found() {
    let root = release_tree();
    let script =
        "{\n  \"scripts\": { \"tauri\": \"tauri\", \"bundle\": \"tauri build -f qa-webdriver\" }\n}\n";
    write(root.path(), "package.json", script);
    write(
        root.path(),
        ".cargo/config.toml",
        "[alias]\nshell = \"build -F qa-webdriver\"\n",
    );

    let found = check(root.path()).expect("checked");

    assert_eq!(found, [named("package.json", 2), named(".cargo/config.toml", 2)]);
}

#[test]
fn default_features_that_reach_the_feature_are_found() {
    let root = release_tree();
    let manifest = format!("{MANIFEST}default = [\"automation\"]\nautomation = [\"qa-webdriver\"]\n");
    write(root.path(), "apps/desktop/Cargo.toml", &manifest);

    let found = check(root.path()).expect("checked");

    let manifest = PathBuf::from("apps/desktop/Cargo.toml");
    assert_eq!(found, [Finding::Default { manifest }]);
}

#[test]
fn a_tree_without_the_shell_manifest_is_an_error() {
    let root = tempfile::tempdir().expect("a folder");

    let error = check(root.path()).expect_err("nothing to check");

    assert!(error.contains("apps/desktop/Cargo.toml"), "{error}");
}
