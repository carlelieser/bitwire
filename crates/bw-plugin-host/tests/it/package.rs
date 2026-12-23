//! The package format of PLUGINS §3: the layout, the digest, the component
//! exports, and the typed refusal for each defect.

use crate::support;

use std::io::Cursor;

use crate::support::{RESOLVER_MANIFEST, bwx, component, resolver_package};
use bw_plugin_host::manifest::ManifestErrorKind;
use bw_plugin_host::package::{Package, PackageErrorKind};
use semver::Version;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;

fn refusal(archive: &[u8]) -> PackageErrorKind {
    Package::read(archive).expect_err("refused").kind
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn a_resolver_package_reads() {
    let wasm = component("resolver-plugin");
    let archive = bwx(&[
        ("plugin.wasm", &wasm),
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("locales/en-US.ftl", b"hello = Hello"),
        ("README.md", b"# Releases"),
        ("signature.sigstore.json", b"{}"),
    ]);
    let package = Package::read(&archive).expect("reads");
    assert_eq!(package.manifest.plugin.id.as_str(), "dev.example.releases");
    assert_eq!(package.component, wasm);
    assert_eq!(
        package.locales,
        vec![("en-US".to_owned(), "hello = Hello".to_owned())]
    );
    assert_eq!(package.signature.as_deref(), Some(&b"{}"[..]));
    assert!(package.icon.is_none());
}

#[test]
fn the_digest_covers_every_file_but_the_signature_in_path_order() {
    let wasm = component("resolver-plugin");
    let files: [(&str, &[u8]); 3] = [
        ("plugin.wasm", &wasm),
        ("README.md", b"# Releases"),
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
    ];
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|(path, _)| *path);
    let lines: String = sorted
        .iter()
        .map(|(path, bytes)| format!("{}  {path}\n", hex(&Sha256::digest(bytes))))
        .collect();
    let expected = hex(&Sha256::digest(lines.as_bytes()));
    let unsigned = Package::read(&bwx(&files)).expect("reads");
    assert_eq!(unsigned.digest.to_hex(), expected);
    let mut signed = files.to_vec();
    signed.push(("signature.sigstore.json", b"{}"));
    assert_eq!(
        Package::read(&bwx(&signed)).expect("reads").digest,
        unsigned.digest
    );
}

/// A third file beside a valid manifest and component, and what it causes.
const EXTRA_FILE_DEFECTS: [(&str, &[u8], PackageErrorKind); 4] = [
    ("run.sh", b"", PackageErrorKind::UnexpectedFile),
    ("../LICENSE", b"", PackageErrorKind::UnsafePath),
    ("locales/../x.ftl", b"", PackageErrorKind::UnsafePath),
    ("locales/en.ftl", &[0xff, 0xfe], PackageErrorKind::NotText),
];

#[test]
fn layout_defects_are_refused_by_kind() {
    let manifest = RESOLVER_MANIFEST.as_bytes();
    let wasm = component("resolver-plugin");
    assert_eq!(refusal(b"not a zip"), PackageErrorKind::NotZip);
    assert_eq!(
        refusal(&bwx(&[("plugin.wasm", &wasm)])),
        PackageErrorKind::MissingManifest
    );
    let no_component = bwx(&[("bitwire-plugin.toml", manifest)]);
    assert_eq!(refusal(&no_component), PackageErrorKind::MissingComponent);
    let bad_manifest = bwx(&[("bitwire-plugin.toml", b"[plugin]"), ("plugin.wasm", &wasm)]);
    let missing_key = PackageErrorKind::Manifest(ManifestErrorKind::MissingKey);
    assert_eq!(refusal(&bad_manifest), missing_key);
    for (path, bytes, kind) in EXTRA_FILE_DEFECTS {
        let archive = bwx(&[
            ("bitwire-plugin.toml", manifest),
            ("plugin.wasm", &wasm),
            (path, bytes),
        ]);
        assert_eq!(refusal(&archive), kind, "{path}");
    }
}

#[test]
fn a_duplicate_file_is_refused() {
    let wasm = component("resolver-plugin");
    let archive = bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
        ("README.md", b"a"),
        ("README.mX", b"b"),
    ]);
    let renamed = rename(archive, b"README.mX", b"README.md");
    assert_eq!(refusal(&renamed), PackageErrorKind::DuplicateFile);
}

/// The archive with every occurrence of the name `from`, in local and
/// central headers, written as `to`: zip writers refuse a duplicate name.
fn rename(mut archive: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    for at in 0..=archive.len() - from.len() {
        if &archive[at..at + from.len()] == from {
            archive[at..at + to.len()].copy_from_slice(to);
        }
    }
    archive
}

#[test]
fn links_and_encrypted_files_are_refused() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_symlink("plugin.wasm", "/etc/passwd", SimpleFileOptions::default())
        .expect("link");
    let linked = zip.finish().expect("finish").into_inner();
    assert_eq!(refusal(&linked), PackageErrorKind::UnsafePath);
    let encrypted = support::flag_encrypted(resolver_package());
    assert_eq!(refusal(&encrypted), PackageErrorKind::Encrypted);
}

#[test]
fn sizes_are_bounded_on_the_bytes_unpacked() {
    let oversized = vec![0_u8; 32 * 1024 * 1024 + 1];
    assert_eq!(refusal(&oversized), PackageErrorKind::TooLarge);
    let bomb = vec![0_u8; 64 * 1024 * 1024 + 1];
    let archive = bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &bomb),
    ]);
    assert!(archive.len() < 1024 * 1024, "zeros deflate small");
    assert_eq!(refusal(&archive), PackageErrorKind::FileTooLarge);
}

#[test]
fn the_component_must_be_a_valid_component() {
    let manifest = RESOLVER_MANIFEST.as_bytes();
    let core_module = b"\0asm\x01\0\0\0";
    assert_eq!(
        refusal(&bwx(&[
            ("bitwire-plugin.toml", manifest),
            ("plugin.wasm", core_module)
        ])),
        PackageErrorKind::NotComponent
    );
    let broken = b"\0asm\x0d\0\x01\0\x07\x05";
    assert_eq!(
        refusal(&bwx(&[
            ("bitwire-plugin.toml", manifest),
            ("plugin.wasm", broken)
        ])),
        PackageErrorKind::InvalidComponent
    );
}

#[test]
fn the_component_must_export_each_extension_kind() {
    let manifest = RESOLVER_MANIFEST.as_bytes();
    let notifier = component("notifier-plugin");
    let archive = bwx(&[("bitwire-plugin.toml", manifest), ("plugin.wasm", &notifier)]);
    let error = Package::read(&archive).expect_err("refused");
    assert_eq!(error.kind, PackageErrorKind::MissingExport);
    assert!(
        error.reason.contains("bitwire:plugin/resolver@1.0.0-rc.1"),
        "{}",
        error.reason
    );
}

#[test]
fn compatibility_checks_the_api_and_the_engine() {
    let package = Package::read(&resolver_package()).expect("reads");
    package
        .check_compatible(&Version::new(0, 0, 0))
        .expect("compatible");
    let newer = RESOLVER_MANIFEST.replace("min-engine = \"0.0.0\"", "min-engine = \"0.3.0\"");
    let archive = bwx(&[
        ("bitwire-plugin.toml", newer.as_bytes()),
        ("plugin.wasm", &component("resolver-plugin")),
    ]);
    let package = Package::read(&archive).expect("reads");
    let error = package
        .check_compatible(&Version::new(0, 2, 9))
        .expect_err("too old");
    assert_eq!(error.kind, PackageErrorKind::EngineTooOld);
    let other_api = RESOLVER_MANIFEST.replace("api = \"1.0.0-rc.1\"", "api = \"1.0.0\"");
    let archive = bwx(&[
        ("bitwire-plugin.toml", other_api.as_bytes()),
        ("plugin.wasm", &component("resolver-plugin")),
    ]);
    let package = Package::read(&archive).expect("reads");
    let error = package
        .check_compatible(&Version::new(0, 3, 0))
        .expect_err("other api");
    assert_eq!(error.kind, PackageErrorKind::ApiMismatch);
}
