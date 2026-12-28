//! A dev-dependency does not reach a release.

use std::fs;

use xtask::release_features::{QA_FEATURES, check};

use super::fixture::{ROOT_MANIFEST, release_tree, support_manifest, write};
use super::found;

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

#[test]
fn a_feature_naming_a_renamed_dependency_is_found() {
    let root = release_tree();
    let manifest = "[package]
name = \"bitwired\"
version = \"0.1.0\"

[dependencies]
engine = { package = \"bw-engine\", path = \"../../crates/bw-engine\" }

[features]
bad = [\"engine/test-support\"]
";
    write(root.path(), "bins/bitwired/Cargo.toml", manifest);

    assert_eq!(
        said(&root),
        [turned_on(
            "bins/bitwired/Cargo.toml",
            "[features] bad",
            "bw-engine/test-support"
        )]
    );
}

#[test]
fn a_feature_naming_a_renamed_workspace_dependency_is_found() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "bw-engine = { path = \"crates/bw-engine\" }",
        "engine = { package = \"bw-engine\", path = \"crates/bw-engine\" }",
    );
    write(root.path(), "Cargo.toml", &shared);
    let manifest = "[package]
name = \"bitwired\"
version = \"0.1.0\"

[dependencies]
engine = { workspace = true }

[features]
bad = [\"engine/test-support\"]
";
    write(root.path(), "bins/bitwired/Cargo.toml", manifest);

    assert_eq!(
        said(&root),
        [turned_on(
            "bins/bitwired/Cargo.toml",
            "[features] bad",
            "bw-engine/test-support"
        )]
    );
}

#[test]
fn a_workspace_dependency_with_only_the_root_package_name_is_found() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "bw-engine = { path = \"crates/bw-engine\" }",
        "engine = { package = \"bw-engine\", path = \"crates/bw-engine\" }",
    );
    write(root.path(), "Cargo.toml", &shared);
    let manifest = "[package]
name = \"bitwired\"
version = \"0.1.0\"

[dependencies]
engine = { workspace = true, features = [\"test-support\"] }
";
    write(root.path(), "bins/bitwired/Cargo.toml", manifest);

    assert_eq!(
        said(&root),
        [turned_on(
            "bins/bitwired/Cargo.toml",
            "[dependencies] engine",
            "bw-engine/test-support"
        )]
    );
}

#[test]
fn a_member_pattern_other_than_folder_star_is_an_error() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "members = [\"crates/*\", \"bins/*\", \"apps/desktop\"]",
        "members = [\"crates/bw-*\", \"bins/*\", \"apps/desktop\"]",
    );
    write(root.path(), "Cargo.toml", &shared);

    let error = check(root.path(), QA_FEATURES).expect_err("a pattern is an error");

    assert!(error.contains("crates/bw-*"), "{error}");
}

#[test]
fn a_member_without_a_manifest_is_an_error() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "members = [\"crates/*\", \"bins/*\", \"apps/desktop\"]",
        "members = [\"crates/*\", \"bins/*\", \"apps/nope\"]",
    );
    write(root.path(), "Cargo.toml", &shared);

    let error = check(root.path(), QA_FEATURES).expect_err("a missing member is an error");

    assert!(error.contains("apps/nope"), "{error}");
}

#[test]
fn a_globbed_folder_without_a_manifest_is_an_error() {
    let root = release_tree();
    fs::create_dir_all(root.path().join("crates/empty")).expect("create the folder");

    let error = check(root.path(), QA_FEATURES).expect_err("a missing manifest is an error");

    assert!(error.contains("empty"), "{error}");
}

#[test]
fn a_glob_folder_that_does_not_exist_is_an_error() {
    let root = release_tree();
    let shared = ROOT_MANIFEST.replace(
        "members = [\"crates/*\", \"bins/*\", \"apps/desktop\"]",
        "members = [\"missing/*\", \"bins/*\", \"apps/desktop\"]",
    );
    write(root.path(), "Cargo.toml", &shared);

    let error = check(root.path(), QA_FEATURES).expect_err("a missing folder is an error");

    assert!(error.contains("missing"), "{error}");
}
