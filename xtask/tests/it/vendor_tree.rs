//! The unpacked tree against its pinned manifest, as the torrent adapter's
//! build script checks it before compiling a file of it.

use std::fs;

use xtask::vendor::Outcome;
use xtask::vendor::tree::{self, Manifest, TreeError};

use crate::support::vendor::{Folders, folders, plain, plain_manifest, run, source};

fn unpacked() -> (Folders, String) {
    let bytes = plain();
    let folders = folders(&bytes);
    let source = source(&bytes);
    assert_eq!(run(&source, &folders), Ok(Outcome::Unpacked));
    (folders, source.tree_sha256)
}

fn refusal(folders: &Folders, pinned: &str) -> String {
    let checked = tree::check(&folders.tree(), &folders.manifest(), pinned);
    checked.expect_err("the tree is not the pinned one").to_string()
}

#[test]
fn the_pinned_tree_passes() {
    let (folders, pinned) = unpacked();

    assert_eq!(tree::check(&folders.tree(), &folders.manifest(), &pinned), Ok(()));
    let manifest = Manifest::of(&folders.tree()).expect("list the tree");
    assert_eq!(manifest.text(), plain_manifest());
}

#[test]
fn a_file_with_one_changed_byte_is_named() {
    let (folders, pinned) = unpacked();
    fs::write(folders.tree().join("include/demo.hpp"), b"int demo();\r").expect("change a byte");

    let refused = refusal(&folders, &pinned);

    assert_eq!(refused, "include/demo.hpp differs from the pinned tree");
}

#[test]
fn an_extra_file_is_named() {
    let (folders, pinned) = unpacked();
    fs::write(folders.tree().join("include/planted.hpp"), b"").expect("add a file");

    let refused = refusal(&folders, &pinned);

    assert_eq!(refused, "include/planted.hpp is not in the pinned tree");
}

#[test]
fn a_missing_file_is_named() {
    let (folders, pinned) = unpacked();
    fs::remove_file(folders.tree().join("COPYING")).expect("remove a file");

    let refused = refusal(&folders, &pinned);

    assert_eq!(refused, "COPYING is missing from the pinned tree");
}

#[test]
fn a_changed_tree_with_a_rewritten_manifest_is_refused() {
    let (folders, pinned) = unpacked();
    fs::write(folders.tree().join("include/planted.hpp"), b"").expect("add a file");
    let forged = Manifest::of(&folders.tree()).expect("list the tree");
    fs::write(folders.manifest(), forged.text()).expect("rewrite the manifest");

    let checked = tree::check(&folders.tree(), &folders.manifest(), &pinned);

    assert_eq!(
        checked,
        Err(TreeError::NoManifest {
            path: folders.manifest()
        })
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_the_tree_is_refused() {
    let (folders, pinned) = unpacked();
    let link = folders.tree().join("include/link.hpp");
    std::os::unix::fs::symlink("/etc/hosts", &link).expect("plant a link");

    let checked = tree::check(&folders.tree(), &folders.manifest(), &pinned);

    assert_eq!(checked, Err(TreeError::NotPlain { path: link }));
}

#[test]
fn a_tree_without_its_manifest_is_unpacked_again() {
    let (folders, _) = unpacked();
    fs::remove_file(folders.manifest()).expect("remove the manifest");
    let bytes = plain();

    assert_eq!(run(&source(&bytes), &folders), Ok(Outcome::Unpacked));

    let manifest = fs::read_to_string(folders.manifest()).expect("the manifest");
    assert_eq!(manifest, plain_manifest());
}

#[test]
fn a_changed_tree_is_unpacked_again() {
    let bytes = plain();
    let folders = folders(&bytes);
    let source = source(&bytes);
    assert_eq!(run(&source, &folders), Ok(Outcome::Unpacked));
    fs::write(folders.tree().join("include/planted.hpp"), b"").expect("add a file");

    assert_eq!(run(&source, &folders), Ok(Outcome::Unpacked));

    assert!(!folders.tree().join("include/planted.hpp").exists());
}
