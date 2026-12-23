//! The plugin host's fixture plugin (`bw-plugin-host/fixtures/resolver`),
//! built for `wasm32-wasip2` by the toolchain running the tests into the
//! same folder the plugin host's tests build it in, and packaged as a
//! file to sideload.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

pub const ID: &str = "dev.example.releases";

const MANIFEST: &str = r#"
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

fn component() -> Vec<u8> {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = crate_dir.join("../../target/plugin-fixture");
    let status = Command::new(env!("CARGO"))
        .args(["build", "--locked", "--quiet", "--target", "wasm32-wasip2"])
        .arg("--manifest-path")
        .arg(crate_dir.join("../../crates/bw-plugin-host/fixtures/resolver/Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .status()
        .expect("the build tool runs");
    assert!(status.success(), "the fixture plugin builds for wasm32-wasip2");
    let built = target.join("wasm32-wasip2/debug/bitwire_plugin_fixture.wasm");
    std::fs::read(built).expect("the fixture component")
}

/// Writes the fixture's package into `folder` and answers its path.
pub fn package(folder: &Path) -> PathBuf {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let files = [
        ("bitwire-plugin.toml", MANIFEST.as_bytes().to_vec()),
        ("plugin.wasm", component()),
    ];
    for (name, bytes) in files {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("start file");
        zip.write_all(&bytes).expect("write file");
    }
    let path = folder.join("fixture.bwx");
    std::fs::write(&path, zip.finish().expect("finish zip").into_inner()).expect("package written");
    path
}
