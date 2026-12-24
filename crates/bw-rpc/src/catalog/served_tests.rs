//! `served` lists what a scope may call, from the table itself.

use bw_core::api::{MAX_HELLO_METHODS, Scope};

use super::{all, served};

const SCOPES: [Scope; 4] = [Scope::Capture, Scope::Read, Scope::Control, Scope::Admin];

/// The methods a `capture` connection may call today, written out.
const CAPTURE: [&str; 5] = [
    "api.hello",
    "engine.status",
    "job.add",
    "job.probe",
    "job.refreshSource",
];

#[test]
fn admin_is_served_every_method_in_the_table_sorted() {
    let mut table: Vec<String> = all().map(|method| method.name.to_owned()).collect();
    table.sort();

    assert_eq!(served(Scope::Admin), table);
}

#[test]
fn no_scope_is_served_more_names_than_a_hello_may_list() {
    for scope in SCOPES {
        assert!(
            served(scope).len() <= MAX_HELLO_METHODS,
            "{scope:?} is served too many methods"
        );
    }
}

#[test]
fn capture_is_served_exactly_its_methods() {
    assert_eq!(served(Scope::Capture), CAPTURE);
}

#[test]
fn a_lower_scope_is_served_fewer_methods_and_none_above_it() {
    let admin = served(Scope::Admin);
    let read = served(Scope::Read);

    assert!(read.len() < admin.len());
    assert!(read.iter().any(|name| name == "plugin.list"));
    assert!(!read.iter().any(|name| name == "plugin.install"));
    assert!(read.iter().all(|name| admin.contains(name)));
}
