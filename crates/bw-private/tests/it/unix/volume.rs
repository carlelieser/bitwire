//! On a volume that keeps no modes, whatever is set reads back as the
//! volume's one mode, so the engine refuses the data folder there (82),
//! and a client that checked it reads it but writes nothing in it (#553).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use bw_private::test_support::keep_no_modes_under;
use bw_private::{CheckedFolder, Refusal};

use super::{state_of, usual_umask};

/// A data folder of the user's, owner-only as set, on a volume that reads
/// back `0755` for everything in it.
fn on_a_volume_without_modes() -> tempfile::TempDir {
    let data = owner_only();
    keep_no_modes_under(data.path(), 0o755);
    data
}

/// A data folder as the engine's start leaves it: owner-only.
fn owner_only() -> tempfile::TempDir {
    let mut builder = tempfile::Builder::new();
    builder.permissions(fs::Permissions::from_mode(0o700));
    builder.tempdir().expect("data folder")
}

fn names_in(data: &tempfile::TempDir) -> Vec<String> {
    let entries = fs::read_dir(data.path()).expect("the data folder reads");
    entries
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn the_engine_refuses_a_data_folder_on_a_volume_that_keeps_no_modes() {
    let _umask = usual_umask();
    let data = on_a_volume_without_modes();

    let ensured = state_of(data.path());

    assert!(matches!(ensured, Err(Refusal::NotKept)), "{ensured:?}");
}

#[test]
fn a_data_folder_the_engine_would_still_repair_is_read_and_never_written() {
    let _umask = usual_umask();
    let data = on_a_volume_without_modes();
    fs::write(data.path().join("token"), "kept").expect("a file the engine left");
    let checked = CheckedFolder::open(data.path()).expect("others may only read it");

    let read = checked.read("token");
    let folder = checked.folder("crashes").map(|_| ());
    let created = checked.create_new("run.lock").map(|_| ());
    let opened = checked.open_or_create("run.lock").map(|_| ());
    let removed = checked.remove_file("token");
    let renamed = checked.rename("token", "moved");

    assert_eq!(read.ok().as_deref(), Some(&b"kept"[..]));
    assert!(!checked.can_write());
    for written in [folder, created, opened, removed, renamed] {
        let error = written.expect_err("written in a folder the engine refuses");
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied, "{error}");
    }
    assert_eq!(names_in(&data), ["token"]);
}

#[test]
fn an_owner_only_data_folder_is_written_in() {
    let _umask = usual_umask();
    let data = owner_only();
    let checked = CheckedFolder::open(data.path()).expect("an owner-only folder");

    let crashes = checked.folder("crashes");

    assert!(checked.can_write());
    assert!(crashes.is_ok_and(|crashes| crashes.can_write()));
    assert!(data.path().join("crashes").is_dir());
}
