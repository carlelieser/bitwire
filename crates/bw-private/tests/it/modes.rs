//! Who may write in a Unix folder, and which folders above the data folder
//! keep it: pure, so on every system, with the account database given.

use bw_private::{
    Account, Accounts, Group, ROOT, UnixFolder, is_private_group, is_safe_above, lets_others_write_unix,
};

const ME: u32 = 1000;
const OTHER: u32 = 1001;
const MY_GROUP: u32 = 1000;
const STAFF: u32 = 20;

/// The account database, the same for every id asked, so each test changes
/// one fact; none for a lookup that fails.
struct Book {
    user: Option<Account>,
    group: Option<Group>,
}

impl Accounts for Book {
    fn user(&self, _: u32) -> Option<Account> {
        self.user.clone()
    }

    fn group(&self, _: u32) -> Option<Group> {
        self.group.clone()
    }
}

/// The user `ana`, whose primary group is `ana`, of no other member.
fn private() -> Book {
    Book {
        user: Some(Account {
            name: "ana".to_owned(),
            gid: MY_GROUP,
        }),
        group: Some(group("ana", &[])),
    }
}

fn group(name: &str, members: &[&str]) -> Group {
    Group {
        name: name.to_owned(),
        members: members.iter().map(|member| (*member).to_owned()).collect(),
    }
}

fn folder(uid: u32, gid: u32, mode: u32) -> UnixFolder {
    UnixFolder {
        uid,
        gid,
        mode,
        has_extended_acl: false,
    }
}

/// A named user's POSIX entry sets the group bits through the mask, so
/// the group that seems the user's own may stand for another user (A-167).
#[test]
fn a_private_group_with_an_extended_access_list_is_not_accepted_as_private() {
    let listed = UnixFolder {
        has_extended_acl: true,
        ..folder(ME, MY_GROUP, GROUP_WRITABLE)
    };

    assert!(!is_private_group(listed, ME, &private()));
    assert!(lets_others_write_unix(listed, ME, &private()));
    assert!(!is_safe_above(listed, ME, &private()));
    assert!(is_safe_above(
        folder(ME, MY_GROUP, GROUP_WRITABLE),
        ME,
        &private()
    ));
}

/// Mine, of my group, which may write: `~/.local` made under umask `002`.
const GROUP_WRITABLE: u32 = 0o40_775;

#[test]
fn a_mode_lets_others_write_when_the_group_or_others_may() {
    let book = Book {
        group: Some(group("staff", &[])),
        ..private()
    };
    let lets = |mode| lets_others_write_unix(folder(ME, STAFF, mode), ME, &book);

    assert!(lets(0o770));
    assert!(lets(0o702));
    assert!(lets(0o41_777));
    assert!(!lets(0o755), "others who may only read");
    assert!(!lets(0o700));
}

#[test]
fn the_users_own_private_group_is_no_one_else() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);
    let as_member = Book {
        group: Some(group("ana", &["ana"])),
        ..private()
    };

    assert!(is_private_group(mine, ME, &private()));
    assert!(!lets_others_write_unix(mine, ME, &private()));
    assert!(is_safe_above(mine, ME, &private()), "kept above the data folder");
    assert!(
        is_private_group(mine, ME, &as_member),
        "the user listed as its member"
    );
}

#[test]
fn a_group_of_a_folder_the_user_does_not_own_is_not_their_own() {
    let theirs = folder(OTHER, MY_GROUP, GROUP_WRITABLE);

    assert!(!is_private_group(theirs, ME, &private()));
    assert!(lets_others_write_unix(theirs, ME, &private()));
}

#[test]
fn a_group_that_is_not_the_users_primary_one_is_not_their_own() {
    let another_group = folder(ME, STAFF, GROUP_WRITABLE);

    assert!(!is_private_group(another_group, ME, &private()));
    assert!(lets_others_write_unix(another_group, ME, &private()));
}

#[test]
fn a_group_named_otherwise_than_the_user_is_not_their_own() {
    let staff = Book {
        group: Some(group("staff", &[])),
        ..private()
    };
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);

    assert!(!is_private_group(mine, ME, &staff));
    assert!(lets_others_write_unix(mine, ME, &staff));
}

#[test]
fn a_group_with_another_member_is_not_the_users_own() {
    let shared = Book {
        group: Some(group("ana", &["ana", "bo"])),
        ..private()
    };
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);

    assert!(!is_private_group(mine, ME, &shared));
    assert!(lets_others_write_unix(mine, ME, &shared));
    assert!(!is_safe_above(mine, ME, &shared));
}

#[test]
fn a_lookup_that_fails_counts_as_another_group() {
    let mine = folder(ME, MY_GROUP, GROUP_WRITABLE);
    let no_user = Book {
        user: None,
        ..private()
    };
    let no_group = Book {
        group: None,
        ..private()
    };

    assert!(!is_private_group(mine, ME, &no_user), "the user not found");
    assert!(!is_private_group(mine, ME, &no_group), "the group not found");
    assert!(lets_others_write_unix(mine, ME, &no_group));
}

#[test]
fn a_folder_anyone_may_write_in_lets_others_write_even_of_the_users_group() {
    assert!(lets_others_write_unix(
        folder(ME, MY_GROUP, 0o40_777),
        ME,
        &private()
    ));
    assert!(lets_others_write_unix(
        folder(ME, MY_GROUP, 0o40_757),
        ME,
        &private()
    ));
}

#[test]
fn a_group_writable_folder_above_is_refused() {
    let staff = Book {
        group: Some(group("staff", &[])),
        ..private()
    };

    assert!(!is_safe_above(folder(ME, STAFF, GROUP_WRITABLE), ME, &staff));
    assert!(!is_safe_above(folder(ME, STAFF, 0o40_757), ME, &staff));
    assert!(
        !is_safe_above(folder(ROOT, MY_GROUP, GROUP_WRITABLE), ME, &private()),
        "root's, of the user's group: no group of root's is the user's own"
    );
}

#[test]
fn a_sticky_folder_above_like_tmp_passes() {
    assert!(is_safe_above(folder(ROOT, 0, 0o41_777), ME, &private()));
    assert!(
        is_safe_above(folder(ROOT, 0, 0o40_755), ME, &private()),
        "root's, closed"
    );
    assert!(
        is_safe_above(folder(ME, STAFF, 0o40_755), ME, &private()),
        "the user's, closed"
    );
    assert!(is_safe_above(folder(ME, STAFF, 0o40_700), ME, &private()));
}

#[test]
fn a_folder_above_of_another_users_is_refused() {
    assert!(!is_safe_above(folder(OTHER, STAFF, 0o40_755), ME, &private()));
    assert!(!is_safe_above(folder(OTHER, STAFF, 0o40_700), ME, &private()));
    assert!(
        !is_safe_above(folder(OTHER, STAFF, 0o41_777), ME, &private()),
        "sticky, but its owner may still rename what it holds"
    );
    assert!(
        !is_safe_above(folder(OTHER, OTHER, 0o40_755), ME, &private()),
        "of another user's own group"
    );
}
