//! The panic hook's folder and run lock (`bw-crash`) are made in the data
//! folder only once the engine has checked it (ARCHITECTURE §9.1): never
//! in one it refuses.

#![cfg(unix)]

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;

use crate::support::{self, command, exit};

#[test]
fn nothing_is_made_in_a_data_folder_the_engine_refuses() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    fs::create_dir(config.data_dir()).expect("data folder");
    // Anyone may write in it: refused with 83, and left as it is.
    fs::set_permissions(config.data_dir(), Permissions::from_mode(0o707)).expect("open it");

    let mut child = command(&config).spawn().expect("spawn bitwired");
    let (status, said) = exit(&mut child);

    assert_eq!(status, Some(83), "{said}");
    let left: Vec<_> = fs::read_dir(config.data_dir())
        .expect("read the data folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert!(left.is_empty(), "made in a refused data folder: {left:?}");
}
