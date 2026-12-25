//! The per-target SBOM check: the expected file list, the check
//! that each exists and is not empty, and the tidy-up of the tool's
//! leftovers, all on a temp folder.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::sbom::{
    BINARIES, Finding, TARGETS, check, cyclonedx_args, expected_files, sbom_for, sbom_path, tidy,
};

/// Writes non-empty SBOM files for every binary and target under `root`.
fn fill_all(root: &Path) {
    for &triple in TARGETS {
        for &binary in BINARIES {
            let path = sbom_path(root, triple, binary);
            fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
            fs::write(path, "{\"bomFormat\":\"CycloneDX\"}\n").expect("write the file");
        }
    }
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, text).expect("write the file");
}

#[test]
fn the_expected_files_are_four_binaries_by_six_targets() {
    let root = Path::new("/tmp/sbom-root");

    let files = expected_files(root);

    assert_eq!(files.len(), 24);
    assert_eq!(files[0], root.join("aarch64-apple-darwin").join("bitwired.cdx.json"));
    assert!(files.contains(&root.join("x86_64-pc-windows-msvc").join("bitwire-desktop.cdx.json")));
    for file in &files {
        assert!(file.starts_with(root), "{file:?} is not under the root");
    }
}

#[test]
fn all_twenty_four_present_passes() {
    let tree = tempfile::tempdir().expect("a folder");
    fill_all(tree.path());

    assert_eq!(check(tree.path()), []);
}

#[test]
fn a_missing_file_is_found() {
    let tree = tempfile::tempdir().expect("a folder");
    fill_all(tree.path());
    fs::remove_file(sbom_path(tree.path(), "aarch64-apple-darwin", "bitwire")).expect("removed");

    assert_eq!(check(tree.path()), [Finding::Missing(sbom_path(
        tree.path(),
        "aarch64-apple-darwin",
        "bitwire"
    ))]);
}

#[test]
fn an_empty_file_is_found() {
    let tree = tempfile::tempdir().expect("a folder");
    fill_all(tree.path());
    let empty = sbom_path(tree.path(), "x86_64-unknown-linux-gnu", "bitwire-nmhost");
    fs::write(&empty, "").expect("wrote an empty file");

    assert_eq!(check(tree.path()), [Finding::Empty(empty)]);
}

#[test]
fn tidy_removes_the_tool_s_leftovers_and_keeps_the_sboms() {
    let tree = tempfile::tempdir().expect("a folder");
    fill_all(tree.path());
    // What cargo-cyclonedx leaves beside the manifests: a stray SBOM at the
    // root, one nested in folders, and a file that is not an SBOM. The tool
    // creates no folders, so the tidy removes files and leaves folders.
    write(tree.path(), "leftover.cdx.json", "{}");
    write(tree.path(), "nested/deeper/leftover.cdx.json", "{}");
    write(tree.path(), "notes.txt", "keep me");

    let kept: Vec<PathBuf> = expected_files(tree.path());
    let removed = tidy(tree.path(), &kept).expect("tidied");

    assert_eq!(
        removed,
        vec![
            tree.path().join("leftover.cdx.json"),
            tree.path().join("nested/deeper/leftover.cdx.json"),
        ]
    );
    assert!(!tree.path().join("leftover.cdx.json").exists());
    assert!(!tree.path().join("nested/deeper/leftover.cdx.json").exists());
    assert!(tree.path().join("notes.txt").exists());
    assert_eq!(check(tree.path()), []);
}

#[test]
fn the_cyclonedx_run_asks_for_the_highest_spec_and_one_target() {
    let args = cyclonedx_args("x86_64-pc-windows-msvc");

    assert_eq!(
        args,
        vec![
            "cyclonedx".to_owned(),
            "--spec-version=1.7".to_owned(),
            "--describe".to_owned(),
            "binaries".to_owned(),
            "--target=x86_64-pc-windows-msvc".to_owned(),
        ]
    );
}

#[test]
fn the_sbom_for_a_binary_is_its_file() {
    let root = Path::new("/tmp/sbom-found");
    // What one run leaves beside the manifests: the four shipped bins, named
    // after their target with a kind suffix, and a leftover of xtask's own.
    let found = vec![
        root.join("apps/desktop/bitwire-desktop_bin.cdx.json"),
        root.join("bins/bitwire/bitwire_bin.cdx.json"),
        root.join("bins/bitwire-nmhost/bitwire-nmhost_bin.cdx.json"),
        root.join("bins/bitwired/bitwired_bin.cdx.json"),
        root.join("xtask/xtask_bin.cdx.json"),
    ];

    assert_eq!(
        sbom_for("bitwired", &found),
        Some(root.join("bins/bitwired/bitwired_bin.cdx.json"))
    );
    assert_eq!(
        sbom_for("bitwire", &found),
        Some(root.join("bins/bitwire/bitwire_bin.cdx.json"))
    );
    assert_eq!(
        sbom_for("bitwire-desktop", &found),
        Some(root.join("apps/desktop/bitwire-desktop_bin.cdx.json"))
    );
    assert_eq!(sbom_for("bitwire-nmhost", &found), Some(root.join("bins/bitwire-nmhost/bitwire-nmhost_bin.cdx.json")));
    // A binary the run made no SBOM for is not claimed by another's file.
    let without = vec![root.join("bins/bitwire/bitwire_bin.cdx.json")];
    assert_eq!(sbom_for("bitwire-desktop", &without), None);
}

#[test]
fn tidy_keeps_files_it_was_told_to() {
    let tree = tempfile::tempdir().expect("a folder");
    fill_all(tree.path());
    let kept_one = sbom_path(tree.path(), "aarch64-apple-darwin", "bitwired");
    let kept_two = tree.path().join("keep-me.cdx.json");
    fs::write(&kept_two, "{}").expect("write the file");

    tidy(tree.path(), &[kept_one.clone(), kept_two.clone()]).expect("tidied");

    assert!(kept_one.exists());
    assert!(kept_two.exists());
}