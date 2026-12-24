//! The check that the release bundle holds every binary §15 lists.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::bundled_binaries::{BUNDLED, Finding, check};

const WORKFLOW: &str = "      - run: build --release --locked -p bitwired -p bitwire -p bitwire-nmhost
      - run: |
          for bin in bitwired bitwire bitwire-nmhost; do cp x y; done
";
const CONFIG: &str =
    r#"{"bundle":{"externalBin":["binaries/bitwired","binaries/bitwire","binaries/bitwire-nmhost"]}}"#;

fn tree(workflow: &str, config: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), ".github/workflows/release.yml", workflow);
    write(root.path(), "apps/desktop/tauri.release.conf.json", config);
    root
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}

#[test]
fn a_complete_release_has_no_finding() {
    let root = tree(WORKFLOW, CONFIG);
    assert_eq!(check(root.path()), Ok(Vec::new()));
}

#[test]
fn a_binary_missing_everywhere_is_found_three_times() {
    let workflow = WORKFLOW
        .replace(" -p bitwire-nmhost", "")
        .replace(" bitwire-nmhost;", ";");
    let config = CONFIG.replace(",\"binaries/bitwire-nmhost\"", "");
    let root = tree(&workflow, &config);
    assert_eq!(
        check(root.path()),
        Ok(vec![
            Finding::NotBuilt("bitwire-nmhost"),
            Finding::NotStaged("bitwire-nmhost"),
            Finding::NotInConfig("bitwire-nmhost"),
        ])
    );
}

#[test]
fn a_prefix_is_not_the_binary() {
    let config = CONFIG.replace("binaries/bitwire-nmhost", "binaries/bitwire-nmhost-old");
    let root = tree(WORKFLOW, &config);
    assert_eq!(
        check(root.path()),
        Ok(vec![Finding::NotInConfig("bitwire-nmhost")])
    );
}

#[test]
fn this_repository_bundles_every_listed_binary() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    assert_eq!(check(&root), Ok(Vec::new()), "binaries: {BUNDLED:?}");
}
