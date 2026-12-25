//! The check that no release build turns on a QA-only feature.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::release_features::{Finding, QA_FEATURES, QaFeature, check};

const MANIFEST: &str = "[package]
name = \"bitwire-desktop\"
version = \"0.1.0\"

[features]
qa-webdriver = [\"dep:tauri-plugin-wdio-webdriver\"]
";

/// A crate's manifest that defines `test-support`, off.
const SUPPORT_MANIFEST: &str = "[package]
name = \"bw-engine\"
version = \"0.1.0\"

[features]
test-support = []
";

/// The crates whose `test-support` no release may turn on, in the table's
/// order.
const SUPPORTED: [&str; 3] = [
    "crates/bw-engine/Cargo.toml",
    "crates/bw-adapter-http/Cargo.toml",
    "crates/bw-adapter-torrent/Cargo.toml",
];

/// A tree with the manifests, the shell's Tauri configs and a release
/// workflow, none of which turns a feature on.
fn release_tree() -> tempfile::TempDir {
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

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}

fn named(path: &str, line: usize, pattern: &'static str) -> Finding {
    Finding::Named {
        path: PathBuf::from(path),
        line,
        pattern,
    }
}

fn found(root: &tempfile::TempDir) -> Vec<Finding> {
    check(root.path(), QA_FEATURES).expect("checked")
}

const BUILD_WITH_IT: &str =
    "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build --features qa-webdriver\n";

#[test]
fn the_repository_never_turns_a_qa_feature_on_in_a_release() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    assert_eq!(check(&root, QA_FEATURES).expect("checked"), []);
}

#[test]
fn a_feature_that_is_defined_but_off_passes() {
    assert_eq!(found(&release_tree()), []);
}

#[test]
fn a_tauri_config_that_names_the_feature_is_found() {
    let root = release_tree();
    let config = "{\n  \"build\": { \"features\": [\"qa-webdriver\"] }\n}\n";
    write(root.path(), "apps/desktop/tauri.release.conf.json", config);

    let expected = [named("apps/desktop/tauri.release.conf.json", 2, "qa-webdriver")];
    assert_eq!(found(&root), expected);
}

#[test]
fn a_renamed_config_in_the_shell_folder_is_found() {
    let root = release_tree();
    let config = "{\n  \"build\": { \"features\": [\"qa-webdriver\"] }\n}\n";
    write(root.path(), "apps/desktop/release.conf.json", config);

    assert_eq!(
        found(&root),
        [named("apps/desktop/release.conf.json", 2, "qa-webdriver")]
    );
}

#[test]
fn a_config_extension_in_capitals_is_still_scanned() {
    let root = release_tree();
    write(
        root.path(),
        "apps/desktop/Release.JSON",
        "{\"features\": [\"qa-webdriver\"]}\n",
    );

    assert_eq!(
        found(&root),
        [named("apps/desktop/Release.JSON", 1, "qa-webdriver")]
    );
}

#[test]
fn a_file_passed_with_config_is_found() {
    let root = release_tree();
    let workflow =
        "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build --config config/release.json\n";
    write(root.path(), ".github/workflows/release.yml", workflow);
    let script = "{\n  \"scripts\": { \"bundle\": \"tauri build -c=config/bundle.toml\" }\n}\n";
    write(root.path(), "package.json", script);
    write(
        root.path(),
        "config/release.json",
        "{\n  \"build\": { \"features\": [\"qa-webdriver\"] }\n}\n",
    );
    write(
        root.path(),
        "config/bundle.toml",
        "[build]\nfeatures = [\"qa-webdriver\"]\n",
    );

    let expected = [
        named("config/bundle.toml", 2, "qa-webdriver"),
        named("config/release.json", 2, "qa-webdriver"),
    ];
    assert_eq!(found(&root), expected);
}

#[test]
fn a_workflow_that_builds_with_the_feature_is_found() {
    let root = release_tree();
    write(root.path(), ".github/workflows/release.yml", BUILD_WITH_IT);

    assert_eq!(
        found(&root),
        [named(".github/workflows/release.yml", 4, "qa-webdriver")]
    );
}

#[test]
fn a_workflow_that_releases_nothing_may_not_name_it_either() {
    let root = release_tree();
    let workflow =
        "jobs:\n  test:\n    steps:\n      - run: cargo clippy -p bitwire-desktop --features qa-webdriver\n";
    write(root.path(), ".github/workflows/ci.yml", workflow);

    assert_eq!(
        found(&root),
        [named(".github/workflows/ci.yml", 4, "qa-webdriver")]
    );
}

#[test]
fn the_equals_form_is_found() {
    let root = release_tree();
    let workflow = "jobs:\n  package:\n    steps:\n      - run: pnpm tauri build --features=qa-webdriver\n";
    write(root.path(), ".github/workflows/release.yml", workflow);

    assert_eq!(
        found(&root),
        [named(".github/workflows/release.yml", 4, "qa-webdriver")]
    );
}

#[test]
fn a_workflow_that_builds_with_all_features_is_found() {
    let root = release_tree();
    let workflow = "jobs:\n  package:\n    steps:\n      - run: cargo build --release --all-features\n";
    write(root.path(), ".github/workflows/release.yml", workflow);

    assert_eq!(
        found(&root),
        [named(".github/workflows/release.yml", 4, "all-features")]
    );
}

#[test]
fn a_script_or_alias_that_names_the_feature_is_found() {
    let root = release_tree();
    let script = "{\n  \"scripts\": { \"bundle\": \"tauri build -f qa-webdriver\" }\n}\n";
    write(root.path(), "package.json", script);
    write(
        root.path(),
        ".cargo/config.toml",
        "[alias]\nshell = \"build -F qa-webdriver\"\n",
    );

    let expected = [
        named("package.json", 2, "qa-webdriver"),
        named(".cargo/config.toml", 2, "qa-webdriver"),
    ];
    assert_eq!(found(&root), expected);
}

#[test]
fn default_features_that_reach_the_feature_are_found() {
    let root = release_tree();
    let manifest = format!("{MANIFEST}default = [\"automation\"]\nautomation = [\"qa-webdriver\"]\n");
    write(root.path(), "apps/desktop/Cargo.toml", &manifest);

    let manifest = PathBuf::from("apps/desktop/Cargo.toml");
    let feature = "qa-webdriver";
    assert_eq!(found(&root), [Finding::Default { manifest, feature }]);
}

#[test]
fn a_release_that_names_test_support_is_found_once() {
    let root = release_tree();
    let workflow = "jobs:\n  package:\n    steps:\n      - run: cargo build --release --features bw-engine/test-support\n";
    write(root.path(), ".github/workflows/release.yml", workflow);

    assert_eq!(
        found(&root),
        [named(".github/workflows/release.yml", 4, "test-support")]
    );
}

#[test]
fn every_test_support_its_default_features_reach_is_found() {
    let root = release_tree();
    let manifest = format!("{SUPPORT_MANIFEST}default = [\"test-support\"]\n");
    for supported in SUPPORTED {
        write(root.path(), supported, &manifest);
    }

    let default = |manifest: &str| Finding::Default {
        manifest: PathBuf::from(manifest),
        feature: "test-support",
    };
    assert_eq!(found(&root), SUPPORTED.map(default));
}

#[test]
fn every_row_of_the_table_is_checked() {
    let root = release_tree();
    let manifest = "[package]\nname = \"bitwired\"\nversion = \"0.1.0\"\n\n[features]\ndefault = [\"qa-crash\"]\nqa-crash = []\n";
    write(root.path(), "bins/bitwired/Cargo.toml", manifest);
    let crash = QaFeature {
        name: "qa-crash",
        manifest: "bins/bitwired/Cargo.toml",
        source_patterns: &["qa-crash"],
        binary_markers: &["BITWIRE_QA_PANIC"],
    };
    let table = [QA_FEATURES[0], crash];

    let findings = check(root.path(), &table).expect("checked");

    let manifest = PathBuf::from("bins/bitwired/Cargo.toml");
    assert_eq!(
        findings,
        [Finding::Default {
            manifest,
            feature: "qa-crash"
        }]
    );
}

#[test]
fn a_tree_without_the_shell_manifest_is_an_error() {
    let root = tempfile::tempdir().expect("a folder");

    let error = check(root.path(), QA_FEATURES).expect_err("nothing to check");

    assert!(error.contains("apps/desktop/Cargo.toml"), "{error}");
}
