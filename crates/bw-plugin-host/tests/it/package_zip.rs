//! The zip forms of PLUGINS §3: one end record, the archive's last 22
//! bytes, describing the one central directory the zip library reads too.

use std::io::{Cursor, Write};

use bw_plugin_host::package::PackageErrorKind;
use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::support::{RESOLVER_MANIFEST, component, rename, resolver_package};

const END_RECORD_BYTES: usize = 22;

fn refusal(archive: &[u8]) -> PackageErrorKind {
    crate::support::read(archive).expect_err("refused").kind
}

/// A resolver package written by `write`, which may set comments or
/// options on the writer before the files go in.
fn written(write: impl FnOnce(&mut ZipWriter<Cursor<Vec<u8>>>), options: SimpleFileOptions) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    write(&mut zip);
    let wasm = component("resolver-plugin");
    let files: [(&str, &[u8]); 2] = [
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
    ];
    for (path, bytes) in files {
        zip.start_file(path, options).expect("start file");
        zip.write_all(bytes).expect("write file");
    }
    zip.finish().expect("finish zip").into_inner()
}

/// An end record that lists no entries at `offset` and names another disk,
/// so the zip library skips it and looks for the next.
fn unusable_end_record(offset: u32) -> Vec<u8> {
    let mut record = b"PK\x05\x06".to_vec();
    record.extend_from_slice(&1_u16.to_le_bytes());
    record.extend_from_slice(&[0; 10]);
    record.extend_from_slice(&offset.to_le_bytes());
    record.extend_from_slice(&0_u16.to_le_bytes());
    record
}

#[test]
fn an_end_record_hidden_in_the_comment_is_refused() {
    let wasm = component("resolver-plugin");
    let twice = crate::support::bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
        ("plugin.wasX", b"\0asm\x0d\0\x01\0"),
    ]);
    let mut archive = rename(twice, b"plugin.wasX", b"plugin.wasm");
    let length = archive.len();
    let fake_at = u32::try_from(length).expect("small archive");
    archive[length - 2..].copy_from_slice(&u16::try_from(END_RECORD_BYTES).expect("fits").to_le_bytes());
    archive.extend(unusable_end_record(fake_at));
    let zip = ZipArchive::new(Cursor::new(&archive[..])).expect("the zip library reads the real directory");
    assert_eq!(zip.len(), 2, "the library merged the two plugin.wasm entries");
    assert_eq!(refusal(&archive), PackageErrorKind::NotZip);
}

#[test]
fn data_before_or_after_the_archive_is_refused() {
    let package = resolver_package();
    let prepended = [b"#!/bin/sh\n".as_slice(), &package].concat();
    assert!(
        ZipArchive::new(Cursor::new(&prepended[..])).is_ok(),
        "the zip library reads it"
    );
    assert_eq!(refusal(&prepended), PackageErrorKind::NotZip);
    let trailing = [package.as_slice(), b"x"].concat();
    assert!(
        ZipArchive::new(Cursor::new(&trailing[..])).is_ok(),
        "the zip library reads it"
    );
    assert_eq!(refusal(&trailing), PackageErrorKind::NotZip);
}

#[test]
fn an_archive_comment_is_refused() {
    let commented = written(
        |zip| zip.set_comment("hello").expect("set comment"),
        SimpleFileOptions::default(),
    );
    assert_eq!(refusal(&commented), PackageErrorKind::NotZip);
}

#[test]
fn a_zip64_end_record_is_refused() {
    let zip64 = written(
        |zip| zip.set_raw_zip64_extensible_data_sector(Box::default()),
        SimpleFileOptions::default(),
    );
    assert_eq!(refusal(&zip64), PackageErrorKind::NotZip);
    let mut marked = resolver_package();
    let count_at = marked.len() - END_RECORD_BYTES + 10;
    marked[count_at..count_at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(refusal(&marked), PackageErrorKind::NotZip);
}

#[test]
fn zip64_sizes_on_an_entry_are_read() {
    let large = written(|_| {}, SimpleFileOptions::default().large_file(true));
    crate::support::read(&large).expect("an entry's zip64 extra field is accepted");
}

/// The central record of `name` declaring `size` unpacked bytes.
fn declare_size(mut archive: Vec<u8>, name: &[u8], size: u32) -> Vec<u8> {
    let at = (0..archive.len() - 46)
        .find(|at| archive[*at..].starts_with(b"PK\x01\x02") && archive[at + 46..].starts_with(name))
        .expect("central record");
    archive[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
    archive
}

#[test]
fn a_symlink_declaring_a_huge_size_is_refused_before_it_is_read() {
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let linked = written(
        |zip| {
            zip.add_symlink("README.md", "/etc/passwd", stored)
                .expect("add symlink")
        },
        SimpleFileOptions::default(),
    );
    let archive = declare_size(linked, b"README.md", u32::MAX - 1);
    assert_eq!(refusal(&archive), PackageErrorKind::UnsafePath);
}
