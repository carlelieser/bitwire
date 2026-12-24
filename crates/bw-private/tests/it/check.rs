//! What is owner-only, and what becomes of a folder already there: pure,
//! so on every system, Windows access lists included.

use bw_private::{Found, Owner, Verdict, decide, is_owner_only_list, is_owner_only_mode};

#[test]
fn a_folder_is_left_repaired_or_refused_by_its_owner_and_access() {
    let found = |owner, is_private| Found { owner, is_private };

    assert_eq!(decide(found(Owner::User, true)), Verdict::Leave);
    assert_eq!(decide(found(Owner::User, false)), Verdict::Repair);
    assert_eq!(decide(found(Owner::Other, false)), Verdict::Refuse);
    assert_eq!(decide(found(Owner::Other, true)), Verdict::Refuse);
    assert_eq!(
        decide(found(Owner::Missing, true)),
        Verdict::Unkept,
        "no owner: no volume keeps it"
    );
    assert_eq!(decide(found(Owner::Missing, false)), Verdict::Unkept);
}

#[test]
fn a_mode_is_owner_only_when_it_gives_nobody_else_anything() {
    assert!(is_owner_only_mode(0o700, 0o700));
    assert!(
        is_owner_only_mode(0o40_700, 0o700),
        "a folder's type bits are not access"
    );
    assert!(is_owner_only_mode(0o500, 0o700), "fewer bits are still private");
    assert!(is_owner_only_mode(0o600, 0o600));
    assert!(!is_owner_only_mode(0o755, 0o700));
    assert!(!is_owner_only_mode(0o710, 0o700));
    assert!(!is_owner_only_mode(0o701, 0o700));
    assert!(!is_owner_only_mode(0o640, 0o600));
    assert!(!is_owner_only_mode(0o700, 0o600), "a file's owner may not run it");
}

const USER: &str = "(A;OICI;FA;;;S-1-5-21-1004336348-1177238915-682003330-1001)";
const SYSTEM: &str = "(A;OICI;FA;;;SY)";

fn list(flags: &str, entries: &[&str]) -> String {
    format!("D:{flags}{}", entries.concat())
}

#[test]
fn an_access_list_read_back_as_it_was_given_is_owner_only() {
    let expected = list("P", &[USER, SYSTEM]);

    assert!(is_owner_only_list(&expected, &expected));
    assert!(
        is_owner_only_list(&list("PAI", &[USER, SYSTEM]), &expected),
        "auto-inherited"
    );
    assert!(
        is_owner_only_list(&list("P", &[SYSTEM, USER]), &expected),
        "another order"
    );
    assert!(
        is_owner_only_list(&list("P", &[USER]), &expected),
        "fewer entries are still private"
    );
}

#[test]
fn an_access_list_that_lets_others_in_is_not_owner_only() {
    let expected = list("P", &[USER, SYSTEM]);
    let everyone = "(A;OICI;FA;;;WD)";
    let inherited = "(A;OICIID;FA;;;BA)";

    assert!(
        !is_owner_only_list(&list("AI", &[USER, SYSTEM]), &expected),
        "not protected"
    );
    assert!(!is_owner_only_list(
        &list("P", &[USER, SYSTEM, everyone]),
        &expected
    ));
    assert!(!is_owner_only_list(&list("P", &[USER, inherited]), &expected));
    assert!(!is_owner_only_list(
        &list("P", &["(A;OICI;FA;;;S-1-5-21-1-2-3-1002)"]),
        &expected
    ));
    assert!(
        !is_owner_only_list("D:NO_ACCESS_CONTROL", &expected),
        "no list lets everyone in"
    );
    assert!(
        !is_owner_only_list("D:P", &expected),
        "an empty list keeps the user out too"
    );
    assert!(!is_owner_only_list("", &expected));
}
