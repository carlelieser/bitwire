//! The engine `bitwire` starts is detached from the terminal it was
//! started from (FEATURES F-5.2, *Engine unavailable*), and from the
//! folder it was started in.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

use bitwire::Process;
use bw_core::location::Location;
use rustix::process::{Pid, getpgid};

#[test]
fn the_started_engine_is_in_a_process_group_of_its_own() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");
    std::fs::write(&program, "#!/bin/sh\nexec sleep 600\n").expect("write script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let location = Location {
        data: dir.path().join("data"),
        config: dir.path().join("config"),
        endpoint: bw_core::paths::endpoint(&dir.path().join("data"), None),
    };

    let mut engine = Process::new(program).spawn(&location).expect("spawn");
    let id = i32::try_from(engine.id()).expect("a pid");
    let pid = Pid::from_raw(id).expect("a running process");
    let group = getpgid(Some(pid)).expect("its group");
    let ours = getpgid(None).expect("our group");
    engine.kill().expect("kill");

    assert_ne!(group, ours, "it shares the group the terminal signals");
    assert_eq!(group, pid, "it leads a group of its own");
}

#[test]
fn the_started_engine_works_in_its_data_folder_which_is_created() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");
    std::fs::write(&program, "#!/bin/sh\npwd -P >&2\n").expect("write script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let data = dir.path().join("new").join("data");
    let location = Location {
        data: data.clone(),
        config: dir.path().join("config"),
        endpoint: bw_core::paths::endpoint(&data, None),
    };

    let mut engine = Process::new(program).spawn(&location).expect("spawn");
    let exited = engine.wait().expect("wait");

    let data = data.canonicalize().expect("the data folder exists");
    assert_eq!(exited.said.trim_end(), data.display().to_string());
}
