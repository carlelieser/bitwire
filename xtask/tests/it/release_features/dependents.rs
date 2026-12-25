//! A library's QA feature reaches a release through a crate that depends
//! on it: a dependency's `features`, the workspace's shared dependencies,
//! or a `crate/feature` in a crate's own features. A dev-dependency does
//! not reach a release.

use super::fixture::{ROOT_MANIFEST, release_tree, support_manifest, write};
use super::found;

/// The findings under `root`, as the check writes them.
fn said(root: &tempfile::TempDir) -> Vec<String> {
    found(root).iter().map(ToString::to_string).collect()
}

fn turned_on(manifest: &str, place: &str, enabled: &str) -> String {
    format!("{manifest}: {place} turns on {enabled}; no release build may turn on a QA feature")
}

#[test]
fn a_dependency_that_turns_test_support_on_is_found_but_not_a_dev_dependency() {
    let root = release_tree();
    let manifest = "[package]
name = \"bitwired\"
version = \"0.1.0\"

[dependencies]
bw-engine = { workspace = true, features = [\"test-support\"] }

[build-dependencies]
engine = { package = \"bw-engine\", path = \"../../crates/bw-engine\", features = [\"test-support\"] }

[target.'cfg(unix)'.dependencies]
bw-adapter-torrent = { path = \"../../crates/bw-adapter-torrent\", features = [\"test-support\"] }

[dev-dependencies]
bw-adapter-http = { path = \"../../crates/bw-adapter-http\", features = [\"test-support\"] }
";
    write(root.path(), "bins/bitwired/Cargo.toml", manifest);

    let at = "bins/bitwired/Cargo.toml";
    assert_eq!(
        said(&root),
        [
            turned_on(at, "[dependencies] bw-engine", "bw-engine/test-support"),
            turned_on(at, "[build-dependencies] engine", "bw-engine/test-support"),
            turned_on(
                at,
                "[target.cfg(unix).dependencies] bw-adapter-torrent",
                "bw-adapter-torrent/test-support"
            ),
        ]
    );
}

#[test]
fn the_workspace_dependencies_turning_test_support_on_are_found() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "bw-engine = { path = \"crates/bw-engine\" }",
        "bw-engine = { path = \"crates/bw-engine\", features = [\"test-support\"] }",
    );
    write(root.path(), "Cargo.toml", &shared);

    assert_eq!(
        said(&root),
        [turned_on(
            "Cargo.toml",
            "[workspace.dependencies] bw-engine",
            "bw-engine/test-support"
        )]
    );
}

#[test]
fn a_feature_that_turns_another_crates_test_support_on_is_found() {
    let root = release_tree();
    let engine = "crates/bw-engine/Cargo.toml";
    let features =
        "default = [\"bw-adapter-http/test-support\"]\nquiet = [\"bw-adapter-torrent?/test-support\"]\n";
    write(
        root.path(),
        engine,
        &format!("{}{features}", support_manifest(engine)),
    );

    assert_eq!(
        said(&root),
        [
            turned_on(engine, "[features] default", "bw-adapter-http/test-support"),
            turned_on(engine, "[features] quiet", "bw-adapter-torrent/test-support"),
        ]
    );
}
