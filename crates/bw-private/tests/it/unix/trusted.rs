//! On the real file system: a client's reads, the settings file, and on
//! macOS extended access lists (A-167).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use bw_private::{
    CheckedFolder, ConfigFolder, ConfigPart, ConfigState, FileRefusal, ensure_config_private, read_private,
};
#[cfg(target_os = "macos")]
use bw_private::{Folder, Refusal};

#[cfg(target_os = "macos")]
use super::state_of;
use super::{folder_with, mode};

fn file_with(folder: &Path, name: &str, mode: u32) -> std::path::PathBuf {
    let path = folder.join(name);
    fs::write(&path, "x").expect("write the file");
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("set its mode");
    path
}

fn run(command: &mut Command) {
    let status = command.status().expect("the system's tool runs");
    assert!(status.success(), "{command:?}");
}

#[test]
fn a_client_reads_a_private_regular_file_and_refuses_a_link_a_pipe_or_an_open_one() {
    let (_dir, folder) = folder_with(0o700);
    let private = file_with(&folder, "rpc.token", 0o600);
    let open = file_with(&folder, "open", 0o644);
    let link = folder.join("link");
    std::os::unix::fs::symlink(&private, &link).expect("plant a link");
    let pipe = folder.join("pipe");
    run(Command::new("mkfifo").arg(&pipe));

    let checked = CheckedFolder::open(&folder).expect("the folder passes");
    let read = |name: &str| read_private(&checked, name);

    assert_eq!(
        read("rpc.token").ok(),
        Some(b"x".to_vec()),
        "{}",
        private.display()
    );
    assert!(matches!(read("link"), Err(FileRefusal::NotAFile)));
    assert!(matches!(read("pipe"), Err(FileRefusal::NotAFile)));
    assert!(
        matches!(read("open"), Err(FileRefusal::NotPrivate)),
        "{}",
        open.display()
    );
    let missing = read("missing");
    assert!(
        matches!(missing, Err(FileRefusal::Unread(error)) if error.kind() == std::io::ErrorKind::NotFound)
    );
}

#[test]
fn bitwires_own_settings_folder_and_file_are_repaired_to_owner_only() {
    let (_dir, folder) = folder_with(0o755);
    let file = file_with(&folder, "config.toml", 0o644);

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!((mode(&folder), mode(&file)), (0o700, 0o600));
}

#[test]
fn a_settings_file_others_may_write_refuses_the_start() {
    let (_dir, folder) = folder_with(0o700);
    let file = file_with(&folder, "config.toml", 0o666);

    assert_eq!(
        ensure_config_private(&file, ConfigFolder::Own),
        Err(ConfigPart::File)
    );
    assert_eq!(mode(&file), 0o666, "changed a file others may write");
}

#[test]
fn a_shared_folder_above_the_settings_file_is_never_changed() {
    let (_dir, shared) = folder_with(0o755);
    let file = file_with(&shared, "config.toml", 0o644);

    let state = ensure_config_private(&file, ConfigFolder::Shared);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!((mode(&shared), mode(&file)), (0o755, 0o600));
}

#[cfg(target_os = "macos")]
fn entries_of(path: &Path) -> String {
    let output = Command::new("ls")
        .arg("-led")
        .arg(path)
        .output()
        .expect("ls runs");
    String::from_utf8(output.stdout).expect("its output is text")
}

#[cfg(target_os = "macos")]
#[test]
fn a_data_folder_with_an_access_list_for_others_has_it_removed_and_starts() {
    let (_dir, path) = folder_with(0o700);
    run(Command::new("chmod")
        .args(["+a", "everyone allow add_file,delete_child"])
        .arg(&path));

    assert!(matches!(state_of(&path), Ok(Folder::Repaired)));
    assert!(!entries_of(&path).contains("allow"), "{}", entries_of(&path));
    assert!(matches!(state_of(&path), Ok(Folder::Kept)));
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_above_that_lets_others_add_a_file_is_refused_and_left_as_it_is() {
    let (_dir, above) = folder_with(0o755);
    run(Command::new("chmod")
        .args(["+a", "everyone allow add_file"])
        .arg(&above));

    let state = state_of(&above.join("data"));

    assert!(matches!(state, Err(Refusal::OthersCanChange)), "{state:?}");
    assert!(entries_of(&above).contains("everyone allow add_file"));
    assert!(!above.join("data").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_above_that_lets_others_only_read_is_accepted() {
    let (_dir, above) = folder_with(0o755);
    run(Command::new("chmod")
        .args(["+a", "everyone allow list,search,readattr"])
        .arg(&above));

    assert!(matches!(state_of(&above.join("data")), Ok(Folder::Made)));
}

/// A list that lets others change the settings file is refused and left
/// (#648); one that lets them only read is removed.
#[cfg(target_os = "macos")]
#[test]
fn a_settings_file_whose_list_lets_others_write_is_refused_and_left() {
    let (_dir, folder) = folder_with(0o700);
    let file = file_with(&folder, "config.toml", 0o600);
    run(Command::new("chmod")
        .args(["+a", "everyone allow write"])
        .arg(&file));

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Err(ConfigPart::File));
    assert!(
        entries_of(&file).contains("everyone allow write"),
        "{}",
        entries_of(&file)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_settings_file_whose_list_lets_others_only_read_has_it_removed() {
    let (_dir, folder) = folder_with(0o700);
    let file = file_with(&folder, "config.toml", 0o600);
    run(Command::new("chmod")
        .args(["+a", "everyone allow read"])
        .arg(&file));

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Private));
    assert!(!entries_of(&file).contains("allow"), "{}", entries_of(&file));
}
