use std::path::{Path, PathBuf};

use bw_integrate::login_item::{LoginItemError, Operation, Running, in_appimage_mount, program};

const MOUNTED: &str = "/tmp/.mount_BitwiAbC123/usr/bin/bitwire-desktop";
const IMAGE: &str = "/home/a/Apps/Bitwire.AppImage";

fn running(is_packaged_appimage: bool, executable: &str, image: Option<&str>) -> Running {
    Running {
        is_packaged_appimage,
        appimage: image.map(Into::into),
        temp: PathBuf::from("/tmp"),
        executable: Ok(PathBuf::from(executable)),
    }
}

#[test]
fn an_appimage_item_names_the_image_never_the_program_in_its_mount() {
    assert_eq!(
        program(running(true, MOUNTED, Some(IMAGE))),
        Ok(PathBuf::from(IMAGE))
    );
    // Its mount says so even when the bundler's mark is missing.
    assert_eq!(
        program(running(false, MOUNTED, Some(IMAGE))),
        Ok(PathBuf::from(IMAGE))
    );
}

#[test]
fn an_appimage_whose_path_the_system_did_not_give_is_refused() {
    for image in [None, Some(""), Some("Bitwire.AppImage")] {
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
