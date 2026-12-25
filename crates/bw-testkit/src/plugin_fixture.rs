//! The plugin host's fixture plugin, built for `wasm32-wasip2` the first
//! time a test asks for it, into `target/plugin-fixture`; nothing built is
//! committed.

use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, Debug)]
pub enum Profile {
    Debug,
    Release,
}

impl Profile {
    pub const ALL: [Self; 2] = [Self::Debug, Self::Release];

    fn folder(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Release => "release",
        }
    }
}

pub fn component(profile: Profile) -> Vec<u8> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let target = crates.join("../target/plugin-fixture");
    let mut build = Command::new(env!("CARGO"));
    build
        .args(["build", "--locked", "--quiet", "--target", "wasm32-wasip2"])
        .arg("--manifest-path")
        .arg(crates.join("bw-plugin-host/fixtures/resolver/Cargo.toml"))
        .arg("--target-dir")
        .arg(&target);
    if matches!(profile, Profile::Release) {
        build.arg("--release");
    }
    let status = build.status().expect("the build tool runs");
    assert!(status.success(), "the fixture plugin builds for wasm32-wasip2");
    let built = target
        .join("wasm32-wasip2")
        .join(profile.folder())
        .join("bitwire_plugin_fixture.wasm");
    std::fs::read(built).expect("the fixture component")
}
