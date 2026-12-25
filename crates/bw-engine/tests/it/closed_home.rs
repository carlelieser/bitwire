//! The home folder decides what the log spells out, so only the engine
//! sets it (A-150): code that sets it on an `EngineConfig` does not
//! compile. nextest runs no doctests, so each probe is compiled here by
//! rustc against the bw-engine library this test was linked with; one
//! probe that must compile shows the harness itself works. A probe that
//! sets the field by struct update is not here: rustc refuses it for the
//! other private fields, whatever `home` is.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The folder this test's dependencies were built in, and the bw-engine
/// library this test was linked with, found through cargo's fingerprint
/// of this test: its dependency on bw-engine names the fingerprint of the
/// library build, whose folder names the library file. A cargo that keeps
/// these otherwise, or two library folders with that fingerprint, fails the
/// test; it never makes it pass.
fn engine_library() -> (PathBuf, PathBuf) {
    let binary = std::env::current_exe().expect("the test binary");
    let deps = binary.parent().expect("its folder").to_path_buf();
    let fingerprints = deps.parent().expect("the profile's folder").join(".fingerprint");
    let linked = linked_fingerprint(&binary, &fingerprints);
    let built: Vec<PathBuf> = std::fs::read_dir(&fingerprints)
        .expect("cargo's fingerprints")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|folder| {
            std::fs::read_to_string(folder.join("lib-bw_engine")).is_ok_and(|text| text == linked)
        })
        .collect();
    let [built] = built.as_slice() else {
        panic!("not one library has the fingerprint this test was linked with: {built:?}");
    };
    let name = built.file_name().expect("a name").to_string_lossy();
    let (_, library_hash) = name.rsplit_once('-').expect("a hashed folder");
    let library = deps.join(format!("libbw_engine-{library_hash}.rlib"));
    assert!(library.is_file(), "no library at {}", library.display());
    (deps, library)
}

/// The fingerprint, as it is written in the library's folder, of the
/// bw-engine this test binary was linked with.
fn linked_fingerprint(binary: &Path, fingerprints: &Path) -> String {
    let stem = binary.file_stem().expect("a name").to_string_lossy().into_owned();
    let (_, hash) = stem.rsplit_once('-').expect("a hashed test binary");
    let package = env!("CARGO_PKG_NAME");
    let test = fingerprints
        .join(format!("{package}-{hash}"))
        .join(format!("test-integration-test-{}.json", env!("CARGO_CRATE_NAME")));
    let test: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&test).expect("cargo's fingerprint of this test"))
            .expect("JSON");
    let linked = test["deps"]
        .as_array()
        .expect("the test's dependencies")
        .iter()
        .find(|dependency| dependency[1] == "bw_engine")
        .and_then(|dependency| dependency[3].as_u64())
        .expect("the test's dependency on bw-engine");
    hex::encode(linked.to_le_bytes())
}

/// The rustc that built this test, which can read its libraries.
fn rustc() -> OsString {
    let beside_cargo = Path::new(env!("CARGO")).with_file_name("rustc");
    if beside_cargo.is_file() {
        beside_cargo.into_os_string()
    } else {
        "rustc".into()
    }
}

/// rustc's verdict on `code`, a library that uses bw-engine.
fn compiled(code: &str) -> Output {
    let (deps, library) = engine_library();
    let folder = tempfile::tempdir().expect("a folder");
    let source = folder.path().join("probe.rs");
    std::fs::write(&source, code).expect("the probe");
    Command::new(rustc())
        .args(["--edition", "2024", "--crate-type", "lib", "--emit", "metadata"])
        .args(["--crate-name", "probe", "--cap-lints", "allow"])
        .arg("-L")
        .arg(format!("dependency={}", deps.display()))
        .arg("--extern")
        .arg(format!("bw_engine={}", library.display()))
        .arg("--out-dir")
        .arg(folder.path())
        .arg(&source)
        .output()
        .expect("rustc runs")
}

#[test]
fn a_probe_that_only_reads_the_config_compiles() {
    let output =
        compiled("pub fn data(config: &bw_engine::EngineConfig) -> &std::path::Path { config.data_dir() }\n");

    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the harness cannot compile a probe: {said}"
    );
}

#[test]
fn no_code_outside_the_engine_sets_the_home_folder() {
    let probes = [
        (
            "pub fn set(mut config: bw_engine::EngineConfig) { config.home = Default::default(); }\n",
            "E0616",
        ),
        (
            "pub fn set(config: bw_engine::EngineConfig) -> bw_engine::EngineConfig {\n    \
             config.with_home(Default::default())\n}\n",
            "E0599",
        ),
        (
            "pub fn set(mut config: bw_engine::EngineConfig) { config.set_home(Default::default()); }\n",
            "E0599",
        ),
    ];

    for (code, refusal) in probes {
        let output = compiled(code);

        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "this sets the home folder: {code}");
        assert!(
            said.contains(refusal),
            "refused for another reason: {code}\n{said}"
        );
    }
}
