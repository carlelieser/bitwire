//! Extended access lists, read back as the system writes them: pure, so
//! on every system (A-167).

use bw_private::{
    FileRefusal, FileStat, Owner, acl_lets_others_change, decide_file, is_extended_posix, parse_acl_text,
    posix_base_mode,
};

const ME: u32 = 501;
const TRUSTED: [u32; 2] = [ME, 0];

/// `acl_to_text`'s own form, as macOS writes it.
fn list(entries: &[&str]) -> String {
    format!("!#acl 1\n{}\n", entries.join("\n"))
}

const EVERYONE: &str = "group:ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C:everyone:12";
const SOMEONE: &str = "user:FFFFEEEE-DDDD-CCCC-BBBB-AAAA000001F6:someone:502";
const MINE: &str = "user:FFFFEEEE-DDDD-CCCC-BBBB-AAAA000001F5:me:501";

fn lets_change(entries: &[&str]) -> bool {
    acl_lets_others_change(&parse_acl_text(&list(entries)), &TRUSTED)
}

#[test]
fn a_folder_above_that_lets_another_add_a_file_is_refused_inherited_or_not() {
    assert!(lets_change(&[&format!("{SOMEONE}:allow:write")]));
    assert!(lets_change(&[&format!(
        "{EVERYONE}:allow,inherited,file_inherit,directory_inherit:write,delete_child"
    )]));
    for right in [
        "append",
        "delete_child",
        "delete",
        "writesecurity",
        "chown",
        "writeattr",
    ] {
        assert!(lets_change(&[&format!("{SOMEONE}:allow:{right}")]), "{right}");
    }
}

#[test]
fn a_folder_above_that_lets_others_only_read_is_accepted() {
    assert!(!lets_change(&[&format!(
        "{EVERYONE}:allow:read,execute,readattr,readextattr,readsecurity"
    )]));
    assert!(!lets_change(&[&format!("{EVERYONE}:deny:delete")]));
    assert!(!lets_change(&[&format!("{MINE}:allow:write,delete,chown")]));
    assert!(!lets_change(&[]));
}

#[test]
fn a_right_or_a_line_it_cannot_read_lets_others_change() {
    assert!(lets_change(&[&format!(
        "{SOMEONE}:allow:read,a_right_of_tomorrow"
    )]));
    assert!(lets_change(&["user:no fields here"]));
    assert!(lets_change(&[&format!("{SOMEONE}:maybe:read")]));
}

/// The version, then tag, rights and id of each entry, little-endian.
fn posix(entries: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut bytes = 2_u32.to_le_bytes().to_vec();
    for (tag, perm, id) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(perm.to_le_bytes());
        bytes.extend(id.to_le_bytes());
    }
    bytes
}

const NO_ID: u32 = u32::MAX;
const BASE: [(u16, u16, u32); 3] = [(0x01, 7, NO_ID), (0x04, 5, NO_ID), (0x20, 0, NO_ID)];

#[test]
fn a_posix_list_beyond_the_modes_three_entries_is_extended() {
    let named = [BASE.as_slice(), &[(0x02, 7, 1001), (0x10, 7, NO_ID)]].concat();

    assert!(!is_extended_posix(&posix(&BASE)));
    assert!(is_extended_posix(&posix(&named)));
    assert!(is_extended_posix(&[1, 2, 3]), "one it cannot read");
}

#[test]
fn the_group_bits_of_a_posix_listed_folder_are_its_groups_own() {
    let named = [BASE.as_slice(), &[(0x02, 7, 1001), (0x10, 7, NO_ID)]].concat();

    assert_eq!(posix_base_mode(0o40_770, &posix(&named)), 0o40_750);
    assert_eq!(posix_base_mode(0o40_770, &[0]), 0o40_770);
}

fn stat(is_regular: bool, owner: Owner, is_private: bool) -> FileStat {
    FileStat {
        is_regular,
        owner,
        is_private,
    }
}

#[test]
fn a_client_reads_only_the_users_own_private_regular_file() {
    assert!(decide_file(stat(true, Owner::User, true)).is_ok());
    assert!(matches!(
        decide_file(stat(false, Owner::User, true)),
        Err(FileRefusal::NotAFile)
    ));
    assert!(matches!(
        decide_file(stat(true, Owner::Other, true)),
        Err(FileRefusal::NotUsers)
    ));
    assert!(matches!(
        decide_file(stat(true, Owner::Missing, true)),
        Err(FileRefusal::NotUsers)
    ));
    assert!(matches!(
        decide_file(stat(true, Owner::User, false)),
        Err(FileRefusal::NotPrivate)
    ));
}
