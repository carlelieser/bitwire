//! Packages built at test time: components come from the checked-in WIT
//! through `wit-component`'s dummy modules, so no WebAssembly toolchain is
//! needed.

#![allow(dead_code)]

use std::io::{Cursor, Write};
use std::path::PathBuf;

use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{ManglingAndAbi, PackageId, Resolve};
use zip::write::SimpleFileOptions;

/// A resolver plugin's manifest that every check accepts.
pub const RESOLVER_MANIFEST: &str = r#"
[plugin]
id = "dev.example.releases"
name = "Releases"
version = "1.2.0"
api = "1.0.0-rc.1"
min-engine = "0.0.0"

[[extension]]
kind = "resolver"
name = "releases"
match = ["https://github.com/*/*/releases/*"]
"#;

pub fn wit_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../wit")
}

pub fn resolve() -> (Resolve, PackageId) {
    let mut resolve = Resolve::default();
    let (package, _) = resolve.push_dir(wit_dir()).expect("wit/ resolves");
    (resolve, package)
}

/// A component of `world` whose exports trap when called.
pub fn component(world: &str) -> Vec<u8> {
    let (resolve, package) = resolve();
    let world = resolve
        .select_world(&[package], Some(world))
        .expect("world exists");
    let mut module = dummy_module(&resolve, world, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8, false)
        .expect("metadata embeds");
    ComponentEncoder::default()
        .module(&module)
        .expect("module is accepted")
        .validate(true)
        .encode()
        .expect("component encodes")
}

/// A zip of `files`, deflated, in the given order.
pub fn bwx(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(*path, SimpleFileOptions::default())
            .expect("start file");
        zip.write_all(bytes).expect("write file");
    }
    zip.finish().expect("finish zip").into_inner()
}

/// `archive` with every entry flagged as encrypted, in its local and
/// central headers, as a writer with a password would leave it.
pub fn flag_encrypted(mut archive: Vec<u8>) -> Vec<u8> {
    for at in 0..archive.len().saturating_sub(10) {
        let flags = match &archive[at..at + 4] {
            b"PK\x03\x04" => at + 6,
            b"PK\x01\x02" => at + 8,
            _ => continue,
        };
        archive[flags] |= 1;
    }
    archive
}

/// A resolver package: the manifest and a resolver-plugin component.
pub fn resolver_package() -> Vec<u8> {
    bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &component("resolver-plugin")),
    ])
}

/// A manifest of the plugin table and one extension of `body`.
pub fn with_extension(body: &str) -> String {
    format!("{}\n[[extension]]\n{body}\n", plugin_table())
}

/// A `[plugin]` table that every check accepts.
pub fn plugin_table() -> &'static str {
    r#"[plugin]
id = "dev.example.test"
name = "Test"
version = "1.0.0"
api = "1.0.0-rc.1"
min-engine = "0.0.0""#
}
