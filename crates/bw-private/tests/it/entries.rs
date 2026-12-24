//! The Windows access list as data, checked on every system.

use bw_private::{Access, Entry, Object, OwnerOnly, Trustee, UserSid, owner_only_entries};

const SID: &str = "S-1-5-21-1004336348-1177238915-682003330-1001";

fn user() -> UserSid {
    UserSid::parse(SID).expect("a SID")
}

#[test]
fn the_user_and_system_have_full_access_and_nothing_is_inherited() {
    let list = owner_only_entries(&user());

    let expected = OwnerOnly {
        owner: user(),
        is_protected: true,
        entries: [
            Entry {
                trustee: Trustee::User(user()),
                access: Access::Full,
            },
            Entry {
                trustee: Trustee::System,
                access: Access::Full,
            },
        ],
    };
    assert_eq!(list, expected);
}

#[test]
fn a_folder_is_the_users_and_passes_its_entries_to_what_is_made_in_it() {
    let sddl = owner_only_entries(&user()).sddl(Object::Folder);

    assert_eq!(sddl, format!("O:{SID}D:P(A;OICI;FA;;;{SID})(A;OICI;FA;;;SY)"));
}

#[test]
fn a_file_and_a_pipe_keep_their_entries_to_themselves() {
    let list = owner_only_entries(&user());

    assert_eq!(
        list.sddl(Object::File),
        format!("O:{SID}D:P(A;;FA;;;{SID})(A;;FA;;;SY)")
    );
    assert_eq!(list.sddl(Object::Pipe), format!("D:P(A;;FA;;;{SID})(A;;FA;;;SY)"));
}

#[test]
fn only_a_sids_string_form_is_a_user_sid() {
    assert_eq!(
        UserSid::parse("S-1-5-18").map(|sid| sid.as_str().to_owned()),
        Some("S-1-5-18".to_owned())
    );
    for text in [
        "",
        "S-",
        "S-1-",
        "S-1--5",
        "s-1-5-18",
        "X-1-5-18",
        "S-1-5-18)(A;;FA;;;WD",
    ] {
        assert_eq!(UserSid::parse(text), None, "{text:?} read as a SID");
    }
}
