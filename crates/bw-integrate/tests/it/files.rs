use bw_integrate::login_item::{AutostartFiles, SystemFiles};

const FILE_NAME: &str = "bitwire.desktop";

#[test]
fn an_entry_is_written_whole_read_back_and_removed() {
    let home = tempfile::tempdir().expect("a folder");
    let folder = home.path().join(".config").join("autostart");
    let file = folder.join(FILE_NAME);

    assert_eq!(SystemFiles.read(&file).expect("read"), None);
    SystemFiles.write(&file, "[Desktop Entry]\n").expect("write");
    SystemFiles
        .write(&file, "[Desktop Entry]\nType=Application\n")
        .expect("rewrite");

    assert_eq!(
        SystemFiles.read(&file).expect("read"),
        Some("[Desktop Entry]\nType=Application\n".to_owned())
    );
    let names: Vec<_> = std::fs::read_dir(&folder)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [FILE_NAME]);

    SystemFiles.remove(&file).expect("remove");
    SystemFiles.remove(&file).expect("remove what is gone");
    assert_eq!(SystemFiles.read(&file).expect("read"), None);
}

/// The new entry replaces the old one whole, by a rename: an entry that may
/// not be written over in place is still replaced.
#[cfg(unix)]
#[test]
fn an_entry_is_replaced_by_a_rename_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().expect("a folder");
    let file = home.path().join(FILE_NAME);
    std::fs::write(&file, "old").expect("the old entry");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).expect("read-only");

    SystemFiles.write(&file, "new").expect("write");

    assert_eq!(std::fs::read_to_string(&file).expect("read"), "new");
}

/// A link planted at the part file's name is replaced, never followed: the
/// file it points at keeps what it held. A part file left over is replaced.
#[cfg(unix)]
#[test]
fn the_part_file_never_follows_a_link_planted_at_its_name() {
    let home = tempfile::tempdir().expect("a folder");
    let file = home.path().join(FILE_NAME);
    let elsewhere = home.path().join("elsewhere");
    std::fs::write(&elsewhere, "kept").expect("a file elsewhere");
    let part = home.path().join(format!(".{FILE_NAME}.part"));
    std::os::unix::fs::symlink(&elsewhere, &part).expect("a planted link");

    SystemFiles.write(&file, "new").expect("write");

    assert_eq!(std::fs::read_to_string(&elsewhere).expect("read"), "kept");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "new");
    assert!(std::fs::symlink_metadata(&part).is_err(), "no part file is left");

    std::fs::write(&part, "left over").expect("a part file left over");
    SystemFiles
        .write(&file, "newer")
        .expect("write over what is left");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "newer");
}
