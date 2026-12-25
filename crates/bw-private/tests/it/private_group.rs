//! The user's-private-group acceptance of a folder above the data folder,
//! with its access list (A-167, #566), and of the data folder itself,
//! whose lists are Bitwire's to remove (#594): pure, so on every system.

use bw_private::{
    AccessList, AclEntry, Principal, is_decided_by_access_list, is_safe_above, lets_others_write_own,
    posix_base_mode,
};

use crate::support::{BASE, Book, ME, MY_GROUP, NO_ID, folder, group, posix, private};

const STAFF: u32 = 20;
/// Mine, of my group, which may write.
const GROUP_WRITABLE: u32 = 0o40_770;
/// Mine, of my group, which may not write: the mask caps every named entry.
const GROUP_READABLE: u32 = 0o40_750;

const USER: u16 = 0x02;
const MASK: u16 = 0x10;

/// Another user's entry that may write, with the mask `mask`.
fn named(mask: u16) -> AccessList {
    let entries = [BASE[0], (USER, 7, 1001), BASE[1], (MASK, mask, NO_ID), BASE[2]];
    AccessList::Posix(posix(&entries))
}

#[test]
fn a_private_group_folder_above_with_a_named_users_entry_is_refused() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);

    assert!(
        is_decided_by_access_list(mine, ME, &private()),
        "its list is read"
    );
    assert!(!is_safe_above(mine.with_access_list(&named(7)), ME, &private()));
}

#[test]
fn a_private_group_folder_above_with_only_the_modes_three_entries_passes() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);
    let base = AccessList::Posix(posix(&BASE));

    assert!(
        is_decided_by_access_list(mine, ME, &private()),
        "its list is read"
    );
    assert!(is_safe_above(mine.with_access_list(&base), ME, &private()));
}

#[test]
fn a_folder_above_its_group_may_not_write_in_passes_with_no_list_read() {
    let capped = folder(ME, MY_GROUP, GROUP_READABLE);

    assert!(
        !is_decided_by_access_list(capped, ME, &private()),
        "no list is read"
    );
    assert!(is_safe_above(capped, ME, &private()));
    assert!(
        is_safe_above(capped.with_access_list(&named(5)), ME, &private()),
        "a named entry the mask caps"
    );
}

#[test]
fn a_group_writable_folder_above_of_another_group_is_refused_with_no_list_read() {
    let staff = Book {
        group: Some(group("staff", &[])),
        ..private()
    };
    let theirs = folder(ME, STAFF, GROUP_WRITABLE);

    assert!(!is_decided_by_access_list(theirs, ME, &staff), "no list is read");
    assert!(!is_safe_above(theirs, ME, &staff));
}

#[test]
fn a_list_its_volume_does_not_keep_passes_and_one_not_read_is_refused() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);

    assert!(is_safe_above(
        mine.with_access_list(&AccessList::Absent),
        ME,
        &private()
    ));
    assert!(!is_safe_above(
        mine.with_access_list(&AccessList::Unread),
        ME,
        &private()
    ));
    assert!(
        !is_safe_above(
            mine.with_access_list(&AccessList::Posix(vec![1, 2, 3])),
            ME,
            &private()
        ),
        "one it cannot parse"
    );
}

#[test]
fn a_macos_list_with_any_entry_keeps_the_group_from_passing_as_private() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);
    let deny = AclEntry {
        principal: Principal::Other,
        is_allow: false,
        rights: vec!["delete".to_owned()],
    };

    assert!(is_safe_above(
        mine.with_access_list(&AccessList::Extended(Vec::new())),
        ME,
        &private()
    ));
    assert!(!is_safe_above(
        mine.with_access_list(&AccessList::Extended(vec![deny])),
        ME,
        &private()
    ));
}

/// The data folder itself, `0770` and of my private group, with another
/// user's `r-x` entry: read by its base entries, its list is Bitwire's to
/// remove, not others' write (#594).
#[test]
fn a_private_group_data_folder_with_a_named_entry_is_not_others_to_write_in() {
    let group_entry = (0x04, 7, NO_ID);
    let entries = [BASE[0], (USER, 5, 1001), group_entry, (MASK, 7, NO_ID), BASE[2]];
    let list = AccessList::Posix(posix(&entries));
    let mode = posix_base_mode(GROUP_WRITABLE, &posix(&entries));
    let mine = folder(ME, MY_GROUP, mode).with_access_list(&list);

    assert!(mine.has_extended_acl, "the list is read as extended");
    assert!(!lets_others_write_own(mine, ME, &private()));
}

#[test]
fn a_data_folder_another_group_may_write_in_is_others_to_write_in_with_or_without_a_list() {
    let staff = Book {
        group: Some(group("staff", &[])),
        ..private()
    };
    let theirs = folder(ME, STAFF, GROUP_WRITABLE);
    let listed = theirs.with_access_list(&named(7));

    assert!(lets_others_write_own(theirs, ME, &staff));
    assert!(lets_others_write_own(listed, ME, &staff));
}

#[test]
fn a_sticky_or_open_folder_above_is_decided_by_its_mode_alone() {
    let sticky = folder(ME, MY_GROUP, 0o41_770);
    let open = folder(ME, MY_GROUP, 0o40_777);

    assert!(!is_decided_by_access_list(sticky, ME, &private()));
    assert!(is_safe_above(sticky, ME, &private()));
    assert!(!is_decided_by_access_list(open, ME, &private()));
    assert!(!is_safe_above(open, ME, &private()));
}
