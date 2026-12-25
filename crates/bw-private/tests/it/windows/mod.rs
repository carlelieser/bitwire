//! Windows access lists, read back from what was made or repaired: exactly
//! the user and SYSTEM, protected from the folder above. The user's SID is
//! the one `whoami` gives, not the crate's own lookup, so the expected list
//! is a literal of the test's own; the accounts the system writes by an
//! alias instead of their SID (the built-in Administrator and Guest, `LA`
//! and `LG`) are skipped, as no literal SID can match them.

use std::io::ErrorKind;

use bw_private::{Folder, create_dir_private, create_file_private, ensure_dir_private};

use self::read::{
    access_list, assert_owner_only, handle_access_list, owner, owner_only_pipe, skipped, user_sid,
};

mod read;

#[test]
fn a_new_folder_and_file_are_the_users() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    let Some(sid) = user_sid() else {
        skipped();
        return;
    };

    create_dir_private(&path).expect("make the folder");
    drop(create_file_private(&path.join("rpc.token")).expect("make the file"));

    assert_eq!(owner(&path), sid);
    assert_eq!(owner(&path.join("rpc.token")), sid);
}

#[test]
fn a_new_folder_has_exactly_the_user_and_system() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    create_dir_private(&path).expect("make the folder");

    assert_owner_only(&access_list(&path), "OICI");
}

#[test]
fn a_file_made_in_the_folder_inherits_only_its_entries() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    create_dir_private(&path).expect("make the folder");

    std::fs::write(path.join("bitwire.db"), "").expect("a file in it");

    let Some(sid) = user_sid() else {
        skipped();
        return;
    };
    let read = access_list(&path.join("bitwire.db"));
    assert_eq!(read.entries, format!("(A;ID;FA;;;{sid})(A;ID;FA;;;SY)"));
}

#[test]
fn a_folder_already_there_is_made_owner_only_then_left() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    std::fs::create_dir(&path).expect("a folder with the access it inherits");

    let first = ensure_dir_private(&path).map(|ensured| ensured.folder);
    let second = ensure_dir_private(&path).map(|ensured| ensured.folder);

    assert!(matches!(first, Ok(Folder::Repaired)), "{first:?}");
    assert!(matches!(second, Ok(Folder::Kept)), "{second:?}");
    assert_owner_only(&access_list(&path), "OICI");
}

#[test]
fn a_new_folder_past_260_characters_is_made_owner_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir
        .path()
        .join("a".repeat(120))
        .join("b".repeat(120))
        .join("data");

    let made = ensure_dir_private(&path).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Made)), "{made:?}");
    assert!(path.is_dir());
}

#[test]
fn a_new_file_has_exactly_the_user_and_system() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    drop(create_file_private(&path).expect("make the file"));

    assert_owner_only(&access_list(&path), "");
}

#[test]
fn a_file_already_there_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");
    std::fs::write(&path, "earlier").expect("an earlier file");

    let made = create_file_private(&path);

    assert_eq!(
        made.map(drop).map_err(|error| error.kind()),
        Err(ErrorKind::AlreadyExists)
    );
    assert_eq!(std::fs::read(&path).expect("read"), b"earlier");
}

#[test]
fn a_pipe_made_with_pipe_security_has_exactly_the_user_and_system() {
    let pipe = owner_only_pipe();

    assert_owner_only(&handle_access_list(&pipe), "");
}
