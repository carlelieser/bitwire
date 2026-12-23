use std::fs;

use xtask::vendor::{self, Outcome, VendorError};

use crate::support::vendor::{Entry, archive, folders, plain, plain_manifest, run, sha256, source};

#[test]
fn only_the_kept_parts_are_unpacked_and_the_manifest_is_recorded() {
    let bytes = plain();
    let folders = folders(&bytes);
    let source = source(&bytes);

    assert_eq!(run(&source, &folders), Ok(Outcome::Unpacked));

    let unpacked = folders.tree();
    let header = fs::read(unpacked.join("include/demo.hpp")).expect("the kept header");
    assert_eq!(header, b"int demo();\n");
    assert!(unpacked.join("COPYING").is_file());
    assert!(!unpacked.join("src").exists(), "a folder that is not kept");
    assert!(!unpacked.join("configure").exists(), "a file that is not kept");
    let manifest = fs::read_to_string(folders.manifest()).expect("the manifest");
    assert_eq!(manifest, plain_manifest());
    assert_eq!(run(&source, &folders), Ok(Outcome::Current));
}

#[test]
fn a_tree_that_is_not_the_pinned_one_is_not_put_in_place() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.tree_sha256 = sha256(b"another tree");

    let refused = run(&source, &folders);

    assert!(
        matches!(refused, Err(VendorError::TreeChecksum(_))),
        "{refused:?}"
    );
    assert!(!folders.is_unpacked());
}

#[test]
fn what_is_unpacked_is_what_was_hashed_whatever_the_file_becomes() {
    let bytes = plain();
    let folders = folders(&bytes);
    let source = source(&bytes);
    let staging = folders.vendor.join("staging");
    fs::create_dir_all(&staging).expect("create staging");
    let private = folders.vendor.join("private");

    let verified = vendor::verify(&source, &folders.archive(), &private).expect("the pinned archive");
    let swapped = archive(&[Entry::File("demo-1.0/include/demo.hpp", b"int swapped();\n")]);
    fs::write(folders.archive(), swapped).expect("rewrite the archive in place");
    verified.unpack(&source, &staging).expect("unpack");

    let header = fs::read(staging.join("include/demo.hpp")).expect("the kept header");
    assert_eq!(header, b"int demo();\n");
    assert!(!private.exists(), "the private copy is removed");
}

#[test]
fn an_archive_with_another_sum_is_not_unpacked() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.sha256 = sha256(b"another archive");

    let refused = run(&source, &folders);

    assert!(matches!(refused, Err(VendorError::Checksum(_))), "{refused:?}");
    assert!(!folders.is_unpacked());
}

#[test]
fn an_archive_of_another_size_is_not_unpacked() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.bytes += 1;

    let refused = run(&source, &folders);

    assert!(matches!(refused, Err(VendorError::Size(_))), "{refused:?}");
    assert!(!folders.is_unpacked());
}

#[test]
fn a_missing_archive_is_named() {
    let folders = folders(b"");
    let mut source = source(b"");
    source.url = source.url.replace("demo-1.0.tar.gz", "absent.tar.gz");

    let refused = run(&source, &folders);

    let Err(VendorError::Io { path, .. }) = refused else {
        panic!("{refused:?}");
    };
    assert!(path.ends_with("absent.tar.gz"), "{}", path.display());
}

fn refused_entry(entries: &[Entry]) -> String {
    let bytes = archive(entries);
    let folders = folders(&bytes);

    let refused = run(&source(&bytes), &folders);

    assert!(!folders.is_unpacked(), "a refused archive was unpacked");
    match refused {
        Err(VendorError::Refused { entry, .. }) => entry,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_link_in_a_kept_folder_is_refused() {
    let entry = refused_entry(&[
        Entry::File("demo-1.0/include/demo.hpp", b"int demo();\n"),
        Entry::Link("demo-1.0/include/escape", "/etc/passwd"),
    ]);

    assert_eq!(entry, "demo-1.0/include/escape");
}

#[test]
fn a_path_leaving_the_folder_is_refused() {
    let entry = refused_entry(&[Entry::File("demo-1.0/include/../../escape", b"x")]);

    assert_eq!(entry, "demo-1.0/include/../../escape");
}

#[test]
fn an_entry_outside_the_archive_folder_is_refused() {
    let entry = refused_entry(&[Entry::File("other/include/demo.hpp", b"x")]);

    assert_eq!(entry, "other/include/demo.hpp");
}

fn private_after_failed_copy(source: &vendor::Source, archive: &std::path::Path) -> bool {
    let folders = folders(b"");
    fs::create_dir_all(&folders.vendor).expect("create the vendor folder");
    let private = folders.vendor.join(".demo.archive");

    let refused = vendor::verify(source, archive, &private);

    assert!(refused.is_err(), "the copy was accepted");
    private.exists()
}

#[test]
fn a_copy_that_checks_out_wrong_leaves_no_private_file() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.sha256 = sha256(b"another archive");

    assert!(!private_after_failed_copy(&source, &folders.archive()));
}

#[cfg(unix)]
#[test]
fn a_copy_that_fails_partway_leaves_no_private_file() {
    let folder = tempfile::tempdir().expect("a temp folder");
    let size = fs::metadata(folder.path()).expect("the folder's size").len();
    let mut source = source(b"");
    source.bytes = size;

    assert!(!private_after_failed_copy(&source, folder.path()));
}
