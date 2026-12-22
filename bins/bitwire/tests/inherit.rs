//! The engine `bitwire` starts inherits none of its pipes but the standard
//! three (FEATURES F-5.2, *Engine unavailable*), so a pipe the shell gave
//! the run ends when the run does, though the engine lives on. The one
//! test in this binary is its only process starting children, so no other
//! child takes the pipe.
#![cfg(unix)]

use std::io::Read;
use std::os::unix::fs::PermissionsExt;

use bitwire::Process;
use bw_core::location::Location;
use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::{FdFlags, fcntl_setfd};

#[test]
fn a_pipe_this_run_holds_ends_when_it_lets_go_while_the_engine_runs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("bitwired");
    std::fs::write(&program, "#!/bin/sh\nexec sleep 600\n").expect("write script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let location = Location {
        data: dir.path().join("data"),
        config: dir.path().join("config"),
        endpoint: bw_core::paths::endpoint(&dir.path().join("data"), None),
    };
    let (mut reader, writer) = std::io::pipe().expect("a pipe");
    fcntl_setfd(&writer, FdFlags::empty()).expect("inheritable, as one a shell gives");
    fcntl_setfl(&reader, OFlags::NONBLOCK).expect("a reader that never waits");

    let mut engine = Process::new(program).spawn(&location).expect("spawn");
    drop(writer);

    let mut byte = [0];
    let read = reader.read(&mut byte);
    engine.kill().expect("kill");
    assert_eq!(
        read.map_err(|error| error.kind()),
        Ok(0),
        "the engine holds the pipe"
    );
}
