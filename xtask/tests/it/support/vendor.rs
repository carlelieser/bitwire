//! Archives, pins, and folders for the `vendor-torrent` tests.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest as _, Sha256};
use tar::{EntryType, Header};
use xtask::vendor::{self, Origin, Outcome, Source, VendorError};

pub enum Entry {
    File(&'static str, &'static [u8]),
    Link(&'static str, &'static str),
}

pub fn archive(entries: &[Entry]) -> Vec<u8> {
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

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The kept files of `plain()`, as the manifest lists them.
pub fn plain_manifest() -> String {
    let copying = b"license\n";
    let header = b"int demo();\n";
    format!(
        "{} 8 COPYING\n{} 12 include/demo.hpp\n",
        sha256(copying),
        sha256(header)
    )
}

/// A pin for `bytes` whose kept tree is `plain()`'s.
pub fn source(bytes: &[u8]) -> Source {
    Source {
        name: "demo".to_owned(),
        version: "1.0".to_owned(),
        license: "MIT".to_owned(),
        url: "https://github.com/arvidn/libtorrent/releases/download/v1.0/demo-1.0.tar.gz".to_owned(),
        bytes: bytes.len() as u64,
        sha256: sha256(bytes),
        tree_sha256: sha256(plain_manifest().as_bytes()),
        root: "demo-1.0".to_owned(),
        keep: vec!["include".to_owned(), "COPYING".to_owned()],
    }
}

pub struct Folders {
    _temp: tempfile::TempDir,
    pub downloads: PathBuf,
    pub vendor: PathBuf,
}

impl Folders {
    pub fn archive(&self) -> PathBuf {
        self.downloads.join("demo-1.0.tar.gz")
    }

    pub fn tree(&self) -> PathBuf {
        self.vendor.join("demo")
    }

    pub fn manifest(&self) -> PathBuf {
        self.vendor.join("demo.manifest")
    }

    pub fn is_unpacked(&self) -> bool {
        self.tree().exists() || self.manifest().exists()
    }
}

pub fn folders(archive: &[u8]) -> Folders {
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

pub fn run(source: &Source, folders: &Folders) -> Result<Outcome, VendorError> {
    vendor::vendor(source, &folders.vendor, Origin::Folder(&folders.downloads))
}

pub fn plain() -> Vec<u8> {
    archive(&[
        Entry::File("demo-1.0/include/demo.hpp", b"int demo();\n"),
        Entry::File("demo-1.0/src/demo.cpp", b"int demo() { return 1; }\n"),
        Entry::File("demo-1.0/configure", b"#!/bin/sh\n"),
        Entry::File("demo-1.0/COPYING", b"license\n"),
    ])
}
