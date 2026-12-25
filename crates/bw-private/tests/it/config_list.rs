//! Whether an access list lets someone not trusted change `config.toml`
//! (A-167, #648): pure, so on every system.

use bw_private::{AccessList, AclEntry, Principal, ROOT, list_lets_others_write};

use crate::support::{BASE, Book, ME, MY_GROUP, NO_ID, group, posix, private};

const USER: u16 = 0x02;
const GROUP: u16 = 0x08;
const MASK: u16 = 0x10;
const MALLORY: u32 = 1001;
const STAFF: u32 = 20;

/// The mode's three entries and `named`, under a mask of `mask`.
fn listed(named: (u16, u16, u32), mask: u16) -> AccessList {
    AccessList::Posix(posix(&[BASE[0], named, BASE[1], (MASK, mask, NO_ID), BASE[2]]))
}

fn lets_write(list: &AccessList) -> bool {
    list_lets_others_write(list, ME, &private())
}

#[test]
fn a_named_user_or_group_that_may_write_lets_others_write() {
    assert!(lets_write(&listed((USER, 0o6, MALLORY), 0o7)));
    assert!(lets_write(&listed((USER, 0o2, MALLORY), 0o7)));
    assert!(lets_write(&listed((GROUP, 0o7, STAFF), 0o7)));
}

/// The grant is what counts: the mask is the owner's to widen again.
#[test]
fn a_named_entry_that_may_write_lets_others_write_under_any_mask() {
    assert!(lets_write(&listed((USER, 0o6, MALLORY), 0o4)));
}

#[test]
fn named_entries_that_only_read_do_not_let_others_write() {
    assert!(!lets_write(&listed((USER, 0o5, MALLORY), 0o7)));
    assert!(!lets_write(&listed((GROUP, 0o4, STAFF), 0o7)));
    assert!(!lets_write(&AccessList::Posix(posix(&BASE))));
    assert!(!lets_write(&AccessList::Absent));
}

#[test]
fn the_user_root_and_the_users_own_private_group_are_trusted() {
    assert!(!lets_write(&listed((USER, 0o7, ME), 0o7)));
    assert!(!lets_write(&listed((USER, 0o7, ROOT), 0o7)));
    assert!(!lets_write(&listed((GROUP, 0o7, MY_GROUP), 0o7)));
}

#[test]
fn the_users_primary_group_shared_with_others_is_not_trusted() {
    let shared = Book {
        group: Some(group("ana", &["bob"])),
        ..private()
    };

    let list = listed((GROUP, 0o6, MY_GROUP), 0o7);

    assert!(list_lets_others_write(&list, ME, &shared));
}

#[test]
fn a_list_not_read_or_not_readable_lets_others_write() {
    assert!(lets_write(&AccessList::Unread));
    assert!(lets_write(&AccessList::Posix(vec![1, 2, 3])));
    assert!(
        lets_write(&listed((0x40, 0o6, MALLORY), 0o7)),
        "a tag it does not know"
    );
}

fn entry(principal: Principal, rights: &[&str]) -> AclEntry {
    AclEntry {
        principal,
        is_allow: true,
        rights: rights.iter().map(|right| (*right).to_owned()).collect(),
    }
}

#[test]
fn a_macos_entry_lets_others_write_by_a_right_that_changes_the_thing() {
    let theirs = |rights| AccessList::Extended(vec![entry(Principal::User(MALLORY), rights)]);
    let everyone = AccessList::Extended(vec![entry(Principal::Other, &["write"])]);
    let mine = AccessList::Extended(vec![entry(Principal::User(ME), &["write", "delete"])]);

    assert!(lets_write(&theirs(&["write"])));
    assert!(lets_write(&theirs(&["writesecurity"])));
    assert!(lets_write(&everyone));
    assert!(!lets_write(&theirs(&["read", "readattr"])));
    assert!(!lets_write(&mine));
}
