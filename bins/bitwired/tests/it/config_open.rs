//! A `config.toml` others could change refuses `bitwired`'s start with 83,
//! marked `target: config`, and its piped stderr names no path (A-167,
//! P-136).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

use bw_core::exit::{self, Part, Refusal, Target};

use crate::support::{self, command, exit};

#[test]
fn a_settings_file_others_can_write_refuses_the_start_with_no_path_on_a_pipe() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    std::fs::create_dir_all(config.data_dir()).expect("create data dir");
    let file = config.data_dir().join("config.toml");
    std::fs::write(&file, "").expect("write config.toml");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o666)).expect("open it to others");

    let mut child = command(&config).spawn().expect("spawn bitwired");
    let (status, stderr) = exit(&mut child);

    assert_eq!(status, Some(i32::from(exit::OTHERS_CAN_CHANGE)), "{stderr}");
    let refused = exit::Refused::read(&stderr).0.expect("a marked refusal first");
    assert_eq!(
        (refused.kind, refused.target, refused.part),
        (
            Some(Refusal::OthersCanChange),
            Some(Target::Config),
            Some(Part::File)
        )
    );
    assert!(!stderr.contains(&dir.path().display().to_string()), "{stderr}");
    let mode = std::fs::metadata(&file).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode, 0o666, "changed a file others may write");
}
