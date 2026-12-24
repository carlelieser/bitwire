//! The plugin host's fixture plugin, as [`bw_testkit::plugin_fixture`]
//! builds it, packaged as a file to sideload.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use bw_testkit::plugin_fixture::{Profile, component};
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

/// Writes the fixture's package into `folder` and answers its path.
pub fn package(folder: &Path) -> PathBuf {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let files = [
        ("bitwire-plugin.toml", MANIFEST.as_bytes().to_vec()),
        ("plugin.wasm", component(Profile::Debug)),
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
