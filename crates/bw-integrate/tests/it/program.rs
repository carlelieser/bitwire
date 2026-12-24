use std::path::{Path, PathBuf};

use bw_integrate::login_item::{LoginItemError, Operation, Running, in_appimage_mount, program};

const MOUNTED: &str = "/tmp/.mount_BitwiAbC123/usr/bin/bitwire-desktop";

fn appimage(image: Option<&str>) -> Running {
    Running {
        is_appimage: true,
        appimage: image.map(Into::into),
        executable: Ok(PathBuf::from(MOUNTED)),
    }
}

#[test]
fn an_appimage_item_names_the_image_never_the_program_in_its_mount() {
    let named = program(appimage(Some("/home/a/Apps/Bitwire.AppImage")));

    assert_eq!(named, Ok(PathBuf::from("/home/a/Apps/Bitwire.AppImage")));
}

#[test]
fn an_appimage_whose_path_the_system_did_not_give_is_refused() {
    for image in [None, Some(""), Some("Bitwire.AppImage")] {
        assert_eq!(
            program(appimage(image)),
            Err(LoginItemError::AppImageUnknown),
            "{image:?}"
        );
    }
}

#[test]
fn an_installed_program_is_named_as_it_runs() {
    let installed = Running {
        is_appimage: false,
        appimage: Some("/home/a/Other.AppImage".into()),
        executable: Ok(PathBuf::from("/usr/bin/bitwire-desktop")),
    };

    assert_eq!(program(installed), Ok(PathBuf::from("/usr/bin/bitwire-desktop")));
}

#[test]
fn an_installed_program_the_system_cannot_find_fails_naming_why() {
    let lost = Running {
        is_appimage: false,
        appimage: None,
        executable: Err("no /proc".to_owned()),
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
