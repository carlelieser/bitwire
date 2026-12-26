use std::path::{Path, PathBuf};

#[cfg(unix)]
use bw_integrate::login_item::is_runnable_by;
use bw_integrate::login_item::{LoginItemError, Operation, Running, in_appimage_mount, program};

const MOUNTED: &str = "/tmp/.mount_BitwiAbC123/usr/bin/bitwire-desktop";
const IMAGE: &str = "/home/a/Apps/Bitwire.AppImage";

fn running(is_packaged_appimage: bool, executable: &str, image: Option<&str>) -> Running {
    Running {
        is_packaged_appimage,
        appimage: image.map(Into::into),
        temp: PathBuf::from("/tmp"),
        executable: Ok(PathBuf::from(executable)),
        is_runnable: |_| false,
    }
}

#[test]
fn an_appimage_item_names_the_image_never_the_program_in_its_mount() {
    assert_eq!(
        program(running(true, MOUNTED, Some(IMAGE))),
        Ok(PathBuf::from(IMAGE))
    );
    assert_eq!(
        program(running(false, MOUNTED, Some(IMAGE))),
        Ok(PathBuf::from(IMAGE))
    );
}

#[test]
fn an_appimage_whose_path_the_system_did_not_give_is_refused() {
    // An image inside the mount is the program's own folder, gone once it
    // is unmounted, whatever the runtime set.
    for image in [None, Some(""), Some("Bitwire.AppImage"), Some(MOUNTED)] {
        assert_eq!(
            program(running(true, MOUNTED, image)),
            Err(LoginItemError::AppImageUnknown),
            "{image:?}"
        );
    }
}

#[test]
fn an_installed_program_is_named_as_it_runs_whatever_appimage_it_inherited() {
    let installed = running(false, "/usr/bin/bitwire-desktop", Some("/home/a/Other.AppImage"));

    assert_eq!(program(installed), Ok(PathBuf::from("/usr/bin/bitwire-desktop")));
}

#[test]
fn an_installed_program_the_system_cannot_find_fails_naming_why() {
    let lost = Running {
        executable: Err("no /proc".to_owned()),
        ..running(false, "", None)
    };

    assert_eq!(
        program(lost),
        Err(LoginItemError::Failed {
            operation: Operation::FindProgram,
            reason: "no /proc".to_owned(),
        })
    );
}

#[test]
fn a_program_in_an_appimages_mount_is_told_from_an_installed_one() {
    let temp = Path::new("/tmp");

    assert!(in_appimage_mount(Path::new(MOUNTED), temp));
    assert!(!in_appimage_mount(Path::new("/usr/bin/bitwire-desktop"), temp));
    assert!(!in_appimage_mount(Path::new("/tmp/build/bitwire-desktop"), temp));
    assert!(!in_appimage_mount(
        Path::new("/opt/.mount_x/bitwire-desktop"),
        temp
    ));
}

#[cfg(unix)]
#[test]
fn a_replaced_program_is_named_only_when_one_is_in_its_place() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let folder = tempfile::tempdir().expect("a folder");
    let installed = folder.path().join("bitwire-desktop");
    let deleted = format!("{} (deleted)", installed.display());
    let replaced = |is_runnable: fn(&Path) -> bool| Running {
        is_runnable,
        ..running(false, &deleted, None)
    };

    std::fs::write(&installed, "").expect("the upgraded program");
    std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755)).expect("executable");
    let user = std::fs::metadata(&installed).expect("its owner").uid();
    assert!(is_runnable_by(&installed, user));
    assert_eq!(program(replaced(|_| true)), Ok(installed.clone()));

    std::fs::remove_file(&installed).expect("none in its place");
    assert!(!is_runnable_by(&installed, user));
    assert_eq!(
        program(replaced(|_| false)),
        Err(LoginItemError::Failed {
            operation: Operation::FindProgram,
            reason: "the running program was replaced, and no program is in its place".to_owned(),
        })
    );
}

#[test]
fn a_program_named_with_the_suffix_is_taken_as_named() {
    let folder = tempfile::tempdir().expect("a folder");
    let other = folder.path().join("bitwire-desktop");
    let named = folder.path().join("bitwire-desktop (deleted)");
    std::fs::write(&other, "").expect("a file of the stripped name");
    std::fs::write(&named, "").expect("a file of the name as given");
    let running_it = |is_runnable: fn(&Path) -> bool| Running {
        is_runnable,
        ..running(false, named.to_str().expect("a UTF-8 path"), None)
    };

    assert_eq!(program(running_it(|_| true)), Ok(named.clone()));
    assert_eq!(
        program(running_it(|path| !path.to_string_lossy().ends_with(" (deleted)"))),
        Err(LoginItemError::Failed {
            operation: Operation::FindProgram,
            reason: "the running program is not one this user may run".to_owned(),
        })
    );
}

#[cfg(unix)]
#[test]
fn a_program_the_system_cannot_look_at_keeps_its_suffix() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let folder = tempfile::tempdir().expect("a folder");
    let named = folder.path().join("bitwire-desktop (deleted)");
    std::fs::write(&named, "").expect("a file of the name as given");
    let owner = std::fs::metadata(&named).expect("its owner").uid();
    if owner == 0 {
        return; // root looks at anything, so no look fails
    }
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o000))
        .expect("the folder closed");
    let result = program(Running {
        is_runnable: |path| path.to_string_lossy().ends_with(" (deleted)"),
        ..running(false, named.to_str().expect("a UTF-8 path"), None)
    });
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o755))
        .expect("the folder open again");
    assert_eq!(result, Ok(named));
}

// Only a Linux folder holds a name that is not UTF-8; macOS refuses one.
#[cfg(target_os = "linux")]
#[test]
fn a_program_named_in_bytes_that_are_not_utf8_is_checked_before_it_is_named() {
    use std::os::unix::ffi::OsStrExt;
    let folder = tempfile::tempdir().expect("a folder");
    let named = folder
        .path()
        .join(std::ffi::OsStr::from_bytes(b"bitwire-\xff (deleted)"));
    std::fs::write(&named, "").expect("a file of the name as given");
    let with = |is_runnable: fn(&Path) -> bool| Running {
        is_runnable,
        executable: Ok(named.clone()),
        ..running(false, "", None)
    };

    assert_eq!(program(with(|_| true)), Ok(named.clone()));
    assert_eq!(
        program(with(|_| false)),
        Err(LoginItemError::Failed {
            operation: Operation::FindProgram,
            reason: "the running program is not one this user may run".to_owned(),
        })
    );
}

#[cfg(unix)]
#[test]
fn only_a_program_the_user_may_run_is_runnable() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("bitwire-desktop");
    std::fs::write(&file, "").expect("a file");
    let user = std::fs::metadata(&file).expect("its owner").uid();
    let mode = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).expect("mode");

    mode(0o644);
    assert!(!is_runnable_by(&file, user), "not executable");
    mode(0o700);
    assert!(is_runnable_by(&file, user));
    if user != 0 {
        assert!(!is_runnable_by(&file, user + 1), "another user's");
    }
    // A root-owned file is runnable by any user, but no host guarantees one
    // at a fixed path, so only check it when `/bin/ls` resolves to one.
    let root_file = std::fs::canonicalize("/bin/ls")
        .ok()
        .filter(|file| std::fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.uid() == 0));
    if let Some(root_file) = root_file {
        assert!(is_runnable_by(&root_file, u32::MAX), "root's");
        let root_link = folder.path().join("root-link");
        std::os::unix::fs::symlink(&root_file, &root_link).expect("a link to root's file");
        assert!(!is_runnable_by(&root_link, u32::MAX), "a link to root's file");
    }
    let link = folder.path().join("link");
    std::os::unix::fs::symlink(&file, &link).expect("a link");
    assert!(!is_runnable_by(&link, user), "a link");
    assert!(!is_runnable_by(folder.path(), user), "a folder");
}
