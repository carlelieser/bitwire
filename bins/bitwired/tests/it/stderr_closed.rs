//! `bitwired` outlives whoever read its stderr: the `bitwire` that started
//! it reads what it says only until that run ends, so a line written after
//! that must not end the engine. Each line goes through one writer; these
//! runs make it write to a pipe nobody reads and see the engine end as it
//! would have anyway, not by a panic.

use crate::support;

use std::process::Command;

use crate::support::command;

/// Runs `bitwired` with a stderr whose reading end is closed.
fn exit_code_unread(bitwired: &mut Command) -> Option<i32> {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let mut child = bitwired.stderr(writer).spawn().expect("spawn bitwired");
    child.wait().expect("wait for bitwired").code()
}

#[test]
fn a_usage_error_nobody_reads_still_exits_2() {
    let mut bitwired = Command::new(env!("CARGO_BIN_EXE_bitwired"));
    bitwired.arg("--not-a-flag");

    assert_eq!(exit_code_unread(&mut bitwired), Some(2));
}

#[test]
fn a_refused_start_nobody_reads_still_exits_with_its_refusal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let mut bitwired = command(&config);
    bitwired.env("BITWIRE_CONNECTIONS_PER_JOB", "not a number");

    assert_eq!(
        exit_code_unread(&mut bitwired),
        Some(i32::from(bw_core::exit::INVALID_SETTINGS))
    );
}
