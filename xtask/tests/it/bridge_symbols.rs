//! The release check for the torrent adapter's test-only bridge symbols.

use std::fs;
use std::path::Path;

use xtask::bridge_symbols::{check, test_symbols};

/// Bytes holding `names` among other symbol-table text.
fn table(names: &[&str]) -> Vec<u8> {
    let mut bytes = b"\x00_ZN7bitwire7Session11add_torrentEv\x00".to_vec();
    for name in names {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
    }
    bytes
}

#[test]
fn a_cxx_shim_and_the_mangled_methods_are_found() {
    let names = [
        "bitwire$cxxbridge1$Session$test_discovery",
        "_ZNK7bitwire7Session14test_discoveryEj",
        "?test_refused@Session@bitwire@@QEBA?AV?$Vec@_N@rust@@XZ",
    ];

    assert_eq!(test_symbols(&table(&names)), names);
}

#[test]
fn a_symbol_named_twice_is_listed_once() {
    let name = "bitwire$cxxbridge1$Session$test_refused";

    assert_eq!(test_symbols(&table(&[name, name])), [name]);
}

#[test]
fn a_test_name_outside_bitwire_is_not_found() {
    let names = [
        "_ZNSt11atomic_flag12test_and_setEv",
        "bitwire$cxxbridge1$Session$listen_port",
    ];

    assert_eq!(test_symbols(&table(&names)), Vec::<String>::new());
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    fs::write(path, bytes).expect("write the file");
}

#[test]
fn the_bridge_archive_and_the_adapter_library_are_scanned() {
    let profile = tempfile::tempdir().expect("a folder");
    let archive = profile
        .path()
        .join("build/bw-adapter-torrent-1a2b/out/libbw_torrent_bridge.a");
    let library = profile.path().join("deps/libbw_adapter_torrent-3c4d.rlib");
    let other = profile.path().join("deps/libbw_core-5e6f.rlib");
    let shim = "bitwire$cxxbridge1$Session$test_refused";
    write(&archive, &table(&[shim]));
    write(&library, &table(&[shim]));
    write(&other, &table(&[shim]));

    let found = check(profile.path()).expect("scanned");

    let files: Vec<_> = found.iter().map(|(file, _)| file.clone()).collect();
    assert_eq!(files, [archive, library]);
}

#[test]
fn a_profile_without_the_bridge_is_an_error() {
    let profile = tempfile::tempdir().expect("a folder");

    assert!(check(profile.path()).is_err());
}
