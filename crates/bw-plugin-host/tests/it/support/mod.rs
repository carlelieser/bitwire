//! Packages built at test time: components come from the checked-in WIT
//! through `wit-component`'s dummy modules, so no WebAssembly toolchain is
//! needed.

pub mod fixture;
pub mod guest;
pub mod host;
pub mod lifecycle;
pub mod ticks;
pub mod timing;
pub mod watched_state;

use std::io::{Cursor, Write};
use std::path::PathBuf;

use bw_plugin_host::package::{Origin, Package, PackageError, Target};
use semver::Version;
use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{ManglingAndAbi, PackageId, Resolve};
use zip::write::SimpleFileOptions;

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

pub fn target() -> Target {
    Target {
        engine: Version::new(0, 2, 0),
        origin: Origin::Sideloaded,
    }
}

pub fn read(archive: &[u8]) -> Result<Package, PackageError> {
    Package::read(archive, &target())
}

pub fn wit_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../wit")
}

pub fn resolve() -> (Resolve, PackageId) {
    let mut resolve = Resolve::default();
    let (package, _) = resolve.push_dir(wit_dir()).expect("wit/ resolves");
    (resolve, package)
}

pub fn component(world: &str) -> Vec<u8> {
    let (resolve, package) = resolve();
    let id = resolve
        .select_world(&[package], Some(world))
        .expect("world exists");
    let module = dummy_module(&resolve, id, ManglingAndAbi::Standard32);
    encode(world, module)
}

pub fn dummy_text(world: &str) -> String {
    let (resolve, package) = resolve();
    let id = resolve
        .select_world(&[package], Some(world))
        .expect("world exists");
    let module = dummy_module(&resolve, id, ManglingAndAbi::Standard32);
    wasmprinter::print_bytes(&module).expect("dummy module prints")
}

pub fn encode_text(world: &str, text: &str) -> Vec<u8> {
    encode(world, wat::parse_str(text).expect("fixture module parses"))
}

fn encode(world: &str, mut module: Vec<u8>) -> Vec<u8> {
    let (resolve, package) = resolve();
    let id = resolve
        .select_world(&[package], Some(world))
        .expect("world exists");
    embed_component_metadata(&mut module, &resolve, id, StringEncoding::UTF8, false)
        .expect("metadata embeds");
    ComponentEncoder::default()
        .module(&module)
        .expect("module is accepted")
        .validate(true)
        .encode()
        .expect("component encodes")
}

pub fn edited(component: &[u8], edit: impl FnOnce(String) -> String) -> Vec<u8> {
    let text = wasmprinter::print_bytes(component).expect("the component prints");
    wat::parse_str(edit(text)).expect("the edited component parses")
}

/// Added after the last item, so no index of the component's own items
/// moves.
pub fn with_items(component: &[u8], items: &str) -> Vec<u8> {
    edited(component, |text| {
        let at = text.rfind(')').expect("the component closes");
        format!("{}{items}\n{}", &text[..at], &text[at..])
    })
}

pub fn component_with_extra_import() -> Vec<u8> {
    let (mut resolve, _) = resolve();
    let extra = "package test:evil;\ninterface ambient { touch: func(); }\n\
                 world evil { include bitwire:plugin/resolver-plugin@1.0.0-rc.1; import ambient; }\n";
    let package = resolve.push_str("evil.wit", extra).expect("extra WIT resolves");
    dummy_component(&resolve, package, "evil")
}

pub fn component_with_mistyped_resolve() -> Vec<u8> {
    let (mut resolve, package) = resolve();
    let resolver = resolve.packages[package].interfaces["resolver"];
    let function = resolve.interfaces[resolver]
        .functions
        .get_mut("resolve")
        .expect("resolver exports resolve");
    function.params.clear();
    function.result = None;
    dummy_component(&resolve, package, "resolver-plugin")
}

fn dummy_component(resolve: &Resolve, package: PackageId, world: &str) -> Vec<u8> {
    let id = resolve
        .select_world(&[package], Some(world))
        .expect("world exists");
    let mut module = dummy_module(resolve, id, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, resolve, id, StringEncoding::UTF8, false).expect("metadata embeds");
    ComponentEncoder::default()
        .module(&module)
        .expect("module is accepted")
        .validate(true)
        .encode()
        .expect("component encodes")
}

pub fn bwx(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(*path, SimpleFileOptions::default())
            .expect("start file");
        zip.write_all(bytes).expect("write file");
    }
    zip.finish().expect("finish zip").into_inner()
}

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

/// Zip writers refuse a duplicate name, so one is renamed after writing.
pub fn rename(mut archive: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    for at in 0..=archive.len() - from.len() {
        if &archive[at..at + from.len()] == from {
            archive[at..at + to.len()].copy_from_slice(to);
        }
    }
    archive
}

pub fn resolver_package() -> Vec<u8> {
    bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &component("resolver-plugin")),
    ])
}

pub fn with_extension(body: &str) -> String {
    format!("{}\n[[extension]]\n{body}\n", plugin_table())
}

pub fn plugin_table() -> &'static str {
    r#"[plugin]
id = "dev.example.test"
name = "Test"
version = "1.0.0"
api = "1.0.0-rc.1"
min-engine = "0.0.0""#
}
