//! The tests that start the real `bitwired` do not run on a machine that has
//! a managed policy, which the binary would read.

use crate::support;

use bw_engine::{NoPolicy, TomlPolicy};

#[test]
fn a_machine_without_a_policy_is_fine() {
    support::require_unmanaged(&NoPolicy);
}

#[test]
#[should_panic(expected = "this machine has a managed policy at")]
fn a_machine_with_a_policy_stops_the_test_naming_where_it_is() {
    let folder = tempfile::tempdir().expect("temp dir");
    let path = folder.path().join("policy.toml");
    std::fs::write(&path, "[connections]\nper_job = 6\n").expect("policy");

    support::require_unmanaged(&TomlPolicy::new(path));
}

#[test]
#[should_panic(expected = "this machine has a managed policy at")]
fn a_policy_that_cannot_be_read_stops_the_test_too() {
    let folder = tempfile::tempdir().expect("temp dir");
    let path = folder.path().join("policy.toml");
    std::fs::write(&path, "= =").expect("policy");

    support::require_unmanaged(&TomlPolicy::new(path));
}
