//! `served` lists what a scope may call, from the table itself.

use bw_core::api::{MAX_HELLO_METHODS, Scope};

use super::{all, served};

#[test]
fn admin_is_served_every_method_in_the_table_sorted_and_within_the_bound() {
    let mut table: Vec<String> = all().map(|method| method.name.to_owned()).collect();
    table.sort();

    assert_eq!(served(Scope::Admin), table);
    assert!(table.len() <= MAX_HELLO_METHODS);
}

#[test]
fn a_lower_scope_is_served_fewer_methods_without_the_admin_ones() {
    let admin = served(Scope::Admin);
    let read = served(Scope::Read);
    let capture = served(Scope::Capture);

    assert!(read.len() < admin.len());
    assert!(capture.len() < read.len());
    assert!(read.iter().any(|name| name == "plugin.list"));
    assert!(!read.iter().any(|name| name == "plugin.install"));
    assert!(read.iter().all(|name| admin.contains(name)));
}
