use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest as _, Sha256};
use tar::{EntryType, Header};
use xtask::vendor::{self, Origin, Outcome, Source, VendorError};

enum Entry {
    File(&'static str, &'static [u8]),
    Link(&'static str, &'static str),
}

fn archive(entries: &[Entry]) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for entry in entries {
        let mut header = Header::new_gnu();
        let (path, data, kind) = match entry {
            Entry::File(path, data) => (*path, *data, EntryType::Regular),
            Entry::Link(path, _) => (*path, &b""[..], EntryType::Symlink),
        };
        if let Entry::Link(_, target) = entry {
            header.set_link_name(target).expect("a link name");
        }
        header.as_gnu_mut().expect("a GNU header").name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_entry_type(kind);
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append(&header, data).expect("append an entry");
    }
    let mut encoder = builder.into_inner().expect("finish the archive");
    encoder.flush().expect("flush");
    encoder.finish().expect("compress")
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn source(bytes: &[u8]) -> Source {
    Source {
        name: "demo".to_owned(),
        version: "1.0".to_owned(),
        license: "MIT".to_owned(),
        url: "https://github.com/arvidn/libtorrent/releases/download/v1.0/demo-1.0.tar.gz".to_owned(),
        bytes: bytes.len() as u64,
        sha256: sha256(bytes),
        root: "demo-1.0".to_owned(),
        keep: vec!["include".to_owned(), "COPYING".to_owned()],
    }
}

struct Folders {
    _temp: tempfile::TempDir,
    downloads: PathBuf,
    vendor: PathBuf,
}

fn folders(archive: &[u8]) -> Folders {
    let temp = tempfile::tempdir().expect("a temp folder");
    let downloads = temp.path().join("downloads");
    fs::create_dir_all(&downloads).expect("create downloads");
    fs::write(downloads.join("demo-1.0.tar.gz"), archive).expect("write the archive");
    let vendor = temp.path().join("vendor");
    Folders {
        _temp: temp,
        downloads,
        vendor,
    }
}

fn run(source: &Source, folders: &Folders) -> Result<Outcome, VendorError> {
    vendor::vendor(source, &folders.vendor, Origin::Folder(&folders.downloads))
}

fn is_unpacked(folders: &Folders) -> bool {
    folders.vendor.join("demo").exists() || folders.vendor.join("demo.sha256").exists()
}

fn plain() -> Vec<u8> {
    archive(&[
        Entry::File("demo-1.0/include/demo.hpp", b"int demo();\n"),
        Entry::File("demo-1.0/src/demo.cpp", b"int demo() { return 1; }\n"),
        Entry::File("demo-1.0/configure", b"#!/bin/sh\n"),
        Entry::File("demo-1.0/COPYING", b"license\n"),
    ])
}

#[test]
fn the_repository_pins_the_addendum_sources_at_their_upstreams() {
    let pins = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(vendor::SOURCES);

    let sources = vendor::load(&pins).expect("the pins parse");

    let pinned: Vec<_> = sources
        .iter()
        .map(|source| {
            (
                source.name.as_str(),
                source.version.as_str(),
                source.sha256.as_str(),
            )
        })
        .collect();
    assert_eq!(
        pinned,
        [
            (
                "libtorrent",
                "2.0.16",
                "8463b8d786141c3923dbf54ab34e5c3312af9913b591239cb0e30f66ead34b9b"
            ),
            (
                "boost",
                "1.93.0",
                "cf649f7bb8113fcafbe5741727e70b39101c231247d20155a180de6c8f4ddb1d"
            ),
        ]
    );
    for source in &sources {
        assert_eq!(vendor::check_upstream(source), Ok(()), "{}", source.name);
    }
}

#[test]
fn a_pin_on_another_host_is_refused() {
    let mut source = source(b"");
    source.url =
        "https://example.org/?https://github.com/arvidn/libtorrent/releases/download/demo.tar.gz".to_owned();

    let refused = vendor::check_upstream(&source);

    assert!(
        matches!(refused, Err(VendorError::NotUpstream { .. })),
        "{refused:?}"
    );
}

#[test]
fn only_the_kept_parts_are_unpacked_and_the_sum_is_recorded() {
    let bytes = plain();
    let folders = folders(&bytes);
    let source = source(&bytes);

    assert_eq!(run(&source, &folders), Ok(Outcome::Unpacked));

    let unpacked = folders.vendor.join("demo");
    let header = fs::read(unpacked.join("include/demo.hpp")).expect("the kept header");
    assert_eq!(header, b"int demo();\n");
    assert!(unpacked.join("COPYING").is_file());
    assert!(!unpacked.join("src").exists(), "a folder that is not kept");
    assert!(!unpacked.join("configure").exists(), "a file that is not kept");
    let stamp = fs::read_to_string(folders.vendor.join("demo.sha256")).expect("the stamp");
    assert_eq!(stamp.trim(), source.sha256);
    assert_eq!(run(&source, &folders), Ok(Outcome::Current));
}

#[test]
fn an_archive_with_another_sum_is_not_unpacked() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.sha256 = sha256(b"another archive");

    let refused = run(&source, &folders);

    assert!(
        matches!(refused, Err(VendorError::Checksum { .. })),
        "{refused:?}"
    );
    assert!(!is_unpacked(&folders));
}

#[test]
fn an_archive_of_another_size_is_not_unpacked() {
    let bytes = plain();
    let folders = folders(&bytes);
    let mut source = source(&bytes);
    source.bytes += 1;

    let refused = run(&source, &folders);

    assert!(matches!(refused, Err(VendorError::Size { .. })), "{refused:?}");
    assert!(!is_unpacked(&folders));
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

    assert!(!is_unpacked(&folders), "a refused archive was unpacked");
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
