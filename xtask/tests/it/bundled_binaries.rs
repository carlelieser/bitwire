//! The check that the release bundle holds every binary §15 lists.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::bundled_binaries::{BUNDLED, Finding, check};

const BUILD: &str = "cargo build --release --locked -p bitwired -p bitwire -p bitwire-nmhost";
const LOOP: &str = "for bin in bitwired bitwire bitwire-nmhost; do";
const COPY: &str = "cp \"target/release/$bin$exe\" \"apps/desktop/binaries/$bin-$triple$exe\"";
const CONFIG: &str =
    r#"{"bundle":{"externalBin":["binaries/bitwired","binaries/bitwire","binaries/bitwire-nmhost"]}}"#;

fn workflow(build: &str, staging_loop: &str, copy: &str) -> String {
    format!("steps:\n  - run: {build}\n  - run: |\n      {staging_loop}\n        {copy}\n      done\n")
}

fn complete() -> String {
    workflow(BUILD, LOOP, COPY)
}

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

fn findings(workflow: &str, config: &str) -> Vec<Finding> {
    check(tree(workflow, config).path()).expect("a readable tree")
}

#[test]
fn a_complete_release_has_no_finding() {
    assert_eq!(findings(&complete(), CONFIG), Vec::new());
}

#[test]
fn a_binary_missing_everywhere_is_found_three_times() {
    let build = BUILD.replace(" -p bitwire-nmhost", "");
    let staging_loop = LOOP.replace(" bitwire-nmhost;", ";");
    let config = CONFIG.replace(",\"binaries/bitwire-nmhost\"", "");
    assert_eq!(
        findings(&workflow(&build, &staging_loop, COPY), &config),
        vec![
            Finding::NotBuilt("bitwire-nmhost"),
            Finding::NotStaged("bitwire-nmhost"),
            Finding::NotInConfig("bitwire-nmhost"),
        ]
    );
}

#[test]
fn a_build_without_only_the_cli_is_found() {
    let build = BUILD.replace(" -p bitwire ", " ");
    assert_eq!(
        findings(&workflow(&build, LOOP, COPY), CONFIG),
        vec![Finding::NotBuilt("bitwire")]
    );
}

#[test]
fn a_staging_loop_without_only_the_cli_is_found() {
    let staging_loop = LOOP.replace(" bitwire ", " ");
    assert_eq!(
        findings(&workflow(BUILD, &staging_loop, COPY), CONFIG),
        vec![Finding::NotStaged("bitwire")]
    );
}

#[test]
fn a_longer_name_does_not_stand_for_the_host() {
    let build = BUILD.replace("-p bitwire-nmhost", "-p bitwire-nmhost-old");
    let staging_loop = LOOP.replace("bitwire-nmhost;", "bitwire-nmhost-old;");
    assert_eq!(
        findings(&workflow(&build, &staging_loop, COPY), CONFIG),
        vec![
            Finding::NotBuilt("bitwire-nmhost"),
            Finding::NotStaged("bitwire-nmhost"),
        ]
    );
}

#[test]
fn a_longer_name_in_the_config_does_not_stand_for_the_host() {
    let config = CONFIG.replace("binaries/bitwire-nmhost", "binaries/bitwire-nmhost-old");
    assert_eq!(
        findings(&complete(), &config),
        vec![Finding::NotInConfig("bitwire-nmhost")]
    );
}

#[test]
fn a_commented_out_line_does_not_stand_for_the_build() {
    let incomplete = BUILD.replace(" -p bitwire-nmhost", "");
    let text = format!("# {BUILD}\n{}", workflow(&incomplete, LOOP, COPY));
    assert_eq!(findings(&text, CONFIG), vec![Finding::NotBuilt("bitwire-nmhost")]);
}

#[test]
fn a_commented_out_loop_does_not_stand_for_the_staging() {
    let incomplete = LOOP.replace(" bitwire-nmhost;", ";");
    let text = format!("  # {LOOP}\n{}", workflow(BUILD, &incomplete, COPY));
    assert_eq!(
        findings(&text, CONFIG),
        vec![Finding::NotStaged("bitwire-nmhost")]
    );
}

#[test]
fn a_copy_that_drops_the_triple_is_found() {
    let copy = COPY.replace("$bin-$triple$exe", "$bin$exe");
    assert_eq!(
        findings(&workflow(BUILD, LOOP, &copy), CONFIG),
        vec![Finding::CopyMisnamed]
    );
}

#[test]
fn this_repository_bundles_every_listed_binary() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    assert_eq!(check(&root), Ok(Vec::new()), "binaries: {BUNDLED:?}");
}
