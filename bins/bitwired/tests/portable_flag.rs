//! A `portable.flag` beside `bitwired` changes nothing until portable mode
//! (F-7.2) and its file vault are built: secrets would still go to the OS
//! keychain, outside the folder (ARCHITECTURE §8.2, §12.3). The one test
//! in this binary writes the only executable it starts, so no child of
//! another test holds it open.

mod support;

use std::process::{Command, Stdio};

use bw_core::paths;
use bw_engine::OsPolicy;
use support::{Daemon, require_unmanaged};

#[test]
fn a_portable_flag_beside_the_program_changes_nothing() {
    require_unmanaged(&OsPolicy::system());
    let dir = tempfile::tempdir().expect("temp dir");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("create bin");
    let built = std::path::Path::new(env!("CARGO_BIN_EXE_bitwired"));
    let program = bin.join(built.file_name().expect("a file name"));
    std::fs::copy(built, &program).expect("copy bitwired");
    std::fs::write(bin.join("portable.flag"), "").expect("write portable.flag");
    let moved = dir.path().join("moved");
    let mut bitwired = Command::new(&program);
    bitwired
        .env("BITWIRE_DATA_DIR", &moved)
        .arg("--download-dir")
        .arg(dir.path().join("downloads"))
        .stderr(Stdio::piped());

    let daemon = Daemon::start(&mut bitwired);

    assert!(paths::endpoint_record(&moved).is_file(), "{}", daemon.said);
    assert!(!bin.join("data").exists(), "the engine moved beside the program");
}
