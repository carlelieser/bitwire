use bw_integrate::login_item::{AutostartFiles, FILE_NAME, SystemFiles};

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
