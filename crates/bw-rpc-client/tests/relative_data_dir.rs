//! A relative `BITWIRE_DATA_DIR` or `--data-dir` names a folder in the
//! working folder of the process that reads it, though the engine that
//! process starts works elsewhere and is given only absolute folders
//! (#519). The one test in this binary is its only reader of the
//! environment and working folder.
#![allow(unsafe_code, reason = "this binary's one test sets its own environment")]

use std::path::Path;

use bw_rpc_client::location;

#[test]
fn a_relative_data_folder_variable_or_flag_is_read_against_the_working_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::env::set_current_dir(dir.path()).expect("enter the temp dir");
    // SAFETY: no other thread of this binary reads the environment.
    unsafe { std::env::set_var("BITWIRE_DATA_DIR", "moved") };

    let found = location::this_user(None).expect("a location");
    let named = location::this_user(Some(Path::new("named"))).expect("a location");

    let working = std::env::current_dir().expect("working folder");
    assert!(found.data().is_absolute(), "{}", found.data().display());
    assert_eq!(found.data(), working.join("moved"));
    assert_eq!(
        (named.data(), named.config()),
        (&*working.join("named"), &*working.join("named"))
    );
}
