//! A relative `BITWIRE_DATA_DIR` names a folder in the working folder of
//! the process that reads it, as a relative `--data-dir` does, though the
//! engine that process starts works in the data folder. The one test in
//! this binary is its only reader of the environment and working folder.
#![allow(unsafe_code, reason = "this binary's one test sets its own environment")]

use bw_rpc_client::location;

#[test]
fn a_relative_data_folder_variable_is_read_against_the_working_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::env::set_current_dir(dir.path()).expect("enter the temp dir");
    // SAFETY: no other thread of this binary reads the environment.
    unsafe { std::env::set_var("BITWIRE_DATA_DIR", "moved") };

    let found = location::this_user(None).expect("a location");

    let expected = std::env::current_dir().expect("working folder").join("moved");
    assert!(found.data().is_absolute(), "{}", found.data().display());
    assert_eq!(found.data(), expected);
}
