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
