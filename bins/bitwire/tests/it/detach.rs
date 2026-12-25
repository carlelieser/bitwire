//! The engine `bitwire` starts is detached from the terminal it was
//! started from (FEATURES F-5.2, *Engine unavailable*), and from the
//! folder it was started in.
#![cfg(unix)]

use bitwire::Process;
use bw_core::location::{Surroundings, locate};
use bw_testkit::executable::write_executable;
use rustix::process::{Pid, getpgid};

#[test]
fn the_started_engine_is_in_a_process_group_of_its_own() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");
    write_executable(&program, "#!/bin/sh\nexec sleep 600\n");
    let location = locate(
        &Surroundings {
            config_dir: Some(dir.path().join("config")),
            ..Surroundings::default()
        },
        Some(&dir.path().join("data")),
    )
    .expect("a location");

    let mut engine = Process::new(program).spawn(&location).expect("spawn");
    let id = i32::try_from(engine.id()).expect("a pid");
    let pid = Pid::from_raw(id).expect("a running process");
    let group = getpgid(Some(pid)).expect("its group");
    let ours = getpgid(None).expect("our group");
    engine.kill().expect("kill");

    assert_ne!(group, ours, "it shares the group the terminal signals");
    assert_eq!(group, pid, "it leads a group of its own");
}

/// The engine works in the root folder, which is always there and never
/// the client's, and the client makes no folder: only the engine makes the
/// data folder (ARCHITECTURE §9.1).
#[test]
fn the_started_engine_works_in_the_root_folder_and_no_folder_is_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");
    write_executable(&program, "#!/bin/sh\npwd -P >&2\n");
    let above = dir.path().join("new");
    let data = above.join("data");
    let location = locate(
        &Surroundings {
            config_dir: Some(dir.path().join("config")),
            ..Surroundings::default()
        },
        Some(&data),
    )
    .expect("a location");

    let mut engine = Process::new(program).spawn(&location).expect("spawn");
    let exited = engine.wait().expect("wait");

    assert_eq!(exited.said.trim_end(), "/");
    assert!(!above.exists(), "the client made a folder for the engine");
}
