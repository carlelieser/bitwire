//! The home folder decides what the log spells out, so only the engine
//! sets it (A-150): code that sets it on an `EngineConfig` does not
//! compile. nextest runs no doctests, so each probe is compiled here by
//! rustc against the bw-engine library this test was linked with; one
//! probe that must compile shows the harness itself works.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The folder this test's dependencies were built in, and bw-engine's
/// library in it.
fn engine_library() -> (PathBuf, PathBuf) {
    let binary = std::env::current_exe().expect("the test binary");
    let deps = binary.parent().expect("its folder").to_path_buf();
    let is_engine = |path: &PathBuf| {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        name.starts_with("libbw_engine-") && name.ends_with(".rlib")
    };
    let library = std::fs::read_dir(&deps)
        .expect("the dependency folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(is_engine)
        .max_by_key(|path| path.metadata().and_then(|metadata| metadata.modified()).ok())
        .expect("bw-engine's library beside the test");
    (deps, library)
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
             bw_engine::EngineConfig { home: Default::default(), ..config }\n}\n",
            "E0451",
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
