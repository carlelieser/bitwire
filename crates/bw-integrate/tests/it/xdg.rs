use std::path::{Path, PathBuf};

use bw_integrate::login_item::{
    App, LoginItemError, LoginItemPort, LoginItemState, Names, Operation, Refreshed, XdgAutostart,
    autostart_folder, entry, exec, exec_target,
};

use crate::support::{MemoryFiles, app, names};

const IMAGE: &str = "/home/a/Apps/Bitwire.AppImage";
const MOVED: &str = "/home/a/Downloads/Bitwire.AppImage";

fn folder() -> PathBuf {
    PathBuf::from("/home/a/.config/autostart")
}

fn file() -> PathBuf {
    folder().join("bitwire.desktop")
}

fn item(files: &MemoryFiles, app: App) -> XdgAutostart<MemoryFiles> {
    XdgAutostart::new(files.clone(), Some(folder()), app)
}

#[test]
fn the_folder_is_the_config_homes_else_the_homes_config() {
    let home = || Some(PathBuf::from("/home/a"));
    let fallback = Some(PathBuf::from("/home/a/.config/autostart"));

    assert_eq!(
        autostart_folder(Some("/home/a/cfg".into()), home()),
        Some(PathBuf::from("/home/a/cfg/autostart"))
    );
    assert_eq!(autostart_folder(None, home()), fallback);
    assert_eq!(autostart_folder(Some("".into()), home()), fallback);
    assert_eq!(autostart_folder(Some("cfg".into()), home()), fallback);
    assert_eq!(autostart_folder(None, None), None);
    assert_eq!(autostart_folder(None, Some(PathBuf::new())), None);
    assert_eq!(autostart_folder(None, Some(PathBuf::from("home/a"))), None);
}

#[test]
fn the_command_quotes_the_program_and_carries_hidden() {
    let exec_of = |path: &str| exec(Path::new(path));

    assert_eq!(
        exec_of("/home/a/My Apps/Bitwire.AppImage"),
        Ok(r#""/home/a/My Apps/Bitwire.AppImage" --hidden"#.to_owned())
    );
    assert_eq!(
        exec_of(r#"/a/$b`c"d\e%f"#),
        Ok(r#""/a/\\$b\\`c\\"d\\\\e%%f" --hidden"#.to_owned())
    );
}

#[test]
fn the_entrys_program_is_read_back_only_from_its_quoted_form() {
    for path in [IMAGE, "/home/a/My Apps/Bit wire", r#"/a/$b`c"d\e%f"#] {
        let exec = exec(Path::new(path)).expect("an Exec value");
        assert_eq!(exec_target(&exec), Some(PathBuf::from(path)), "{exec}");
    }
    assert_eq!(exec_target("/usr/bin/bitwire-desktop --hidden"), None);
    assert_eq!(exec_target(r#""/a/b%c" --hidden"#), None);
    assert_eq!(exec_target(r#""/a/b"#), None);
}

#[test]
fn a_program_the_entry_cannot_hold_is_refused() {
    // A line break would add a key; no control character belongs in a path.
    for control in ['\n', '\r', '\t', '\0', '\u{1b}', '\u{7f}'] {
        let path = format!("/a/b{control}c");
        assert_eq!(
            exec(Path::new(&path)),
            Err(LoginItemError::UnwritablePath),
            "{path:?}"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let not_utf8 = std::ffi::OsStr::from_bytes(b"/a/\xff");
        assert_eq!(exec(Path::new(not_utf8)), Err(LoginItemError::UnwritablePath));
    }
}

#[test]
fn turning_it_on_writes_an_entry_starting_the_appimage_hidden() {
    let files = MemoryFiles::default();

    let state = item(&files, app(IMAGE)).set(true);

    assert_eq!(state, Ok(LoginItemState::On));
    let entry = files.get(&file()).expect("an entry");
    let lines: Vec<&str> = entry.lines().collect();
    assert_eq!(lines.first(), Some(&"[Desktop Entry]"));
    assert!(lines.contains(&"Type=Application"), "{entry}");
    assert!(lines.contains(&"Name=Bitwire"), "{entry}");
    assert!(
        lines.contains(&r#"Exec="/home/a/Apps/Bitwire.AppImage" --hidden"#),
        "{entry}"
    );
}

#[test]
fn an_appimage_with_no_path_is_refused_and_nothing_is_written() {
    let files = MemoryFiles::default();
    let unknown = App {
        names: names(),
        program: Err(LoginItemError::AppImageUnknown),
    };

    let state = item(&files, unknown).set(true);

    assert_eq!(state, Err(LoginItemError::AppImageUnknown));
    assert!(files.is_empty());
}

#[test]
fn turning_it_off_removes_the_entry() {
    let files = MemoryFiles::default();
    let item = item(&files, app(IMAGE));
    item.set(true).expect("on");

    let state = item.set(false);

    assert_eq!(state, Ok(LoginItemState::Off));
    assert_eq!(files.get(&file()), None);
}

#[test]
fn turning_it_off_needs_no_program() {
    let files = MemoryFiles::default();
    files.put(&file(), "[Desktop Entry]\nExec=/old --hidden\n");
    let unknown = App {
        names: names(),
        program: Err(LoginItemError::AppImageUnknown),
    };

    assert_eq!(item(&files, unknown).set(false), Ok(LoginItemState::Off));
    assert!(files.is_empty());
}

#[test]
fn the_entry_on_disk_is_the_truth() {
    let files = MemoryFiles::default();
    let item = item(&files, app(IMAGE));
    let read = |contents: Option<&str>| {
        if let Some(contents) = contents {
            files.put(&file(), contents);
        }
        item.status()
    };

    assert_eq!(read(None), Ok(LoginItemState::Off));
    assert_eq!(
        read(Some("[Desktop Entry]\nExec=/x --hidden\n")),
        Ok(LoginItemState::On)
    );
    assert_eq!(
        read(Some("[Desktop Entry]\nHidden = true\n")),
        Ok(LoginItemState::Off)
    );
    assert_eq!(
        read(Some("[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n")),
        Ok(LoginItemState::Off)
    );
    assert_eq!(
        read(Some(
            "[Desktop Entry]\nExec=/x\n[Desktop Action a]\nHidden=true\n"
        )),
        Ok(LoginItemState::On)
    );
}

#[test]
fn with_no_autostart_folder_there_is_no_item() {
    let item = XdgAutostart::new(MemoryFiles::default(), None, app(IMAGE));

    assert_eq!(item.status(), Err(LoginItemError::Unavailable));
    assert_eq!(item.set(true), Err(LoginItemError::Unavailable));
    assert_eq!(item.open_settings(), Err(LoginItemError::Unavailable));
}

#[test]
fn a_failed_write_names_the_operation_and_why() {
    let item = item(&MemoryFiles::failing(), app(IMAGE));

    let failed = |operation| {
        Err(LoginItemError::Failed {
            operation,
            reason: "the disk is read-only".to_owned(),
        })
    };
    assert_eq!(item.status(), failed(Operation::Read));
    assert_eq!(item.set(true), failed(Operation::Write));
    assert_eq!(item.set(false), failed(Operation::Remove));
}

#[test]
fn a_debug_build_writes_its_own_entry() {
    let files = MemoryFiles::default();
    let debug = App {
        names: Names::of("Bitwire", true),
        ..app(IMAGE)
    };

    item(&files, debug).set(true).expect("on");

    let entry = files
        .get(&folder().join("bitwire-dev.desktop"))
        .expect("an entry");
    assert!(entry.lines().any(|line| line == "Name=Bitwire (dev)"), "{entry}");
    assert_eq!(files.get(&file()), None);
}

#[test]
fn a_start_rewrites_an_entry_whose_program_is_gone() {
    let files = MemoryFiles::default();
    files.put(&file(), &entry("Bitwire", Path::new(IMAGE)).expect("an entry"));

    let refreshed = item(&files, app(MOVED)).refresh(&|_| Ok(false));

    assert_eq!(refreshed, Ok(Refreshed::Rewritten));
    assert_eq!(files.get(&file()), entry("Bitwire", Path::new(MOVED)).ok());
}

#[test]
fn a_start_leaves_an_entry_naming_another_copy_that_exists() {
    let files = MemoryFiles::default();
    let written = entry("Bitwire", Path::new(IMAGE)).expect("an entry");
    files.put(&file(), &written);
    let item = item(&files, app(MOVED));

    assert_eq!(item.refresh(&|_| Ok(true)), Ok(Refreshed::OtherCopy));
    assert_eq!(files.get(&file()), Some(written.clone()));

    let turned_off = format!("{written}Hidden=true\n");
    files.put(&file(), &turned_off);
    assert_eq!(item.refresh(&|_| Ok(false)), Ok(Refreshed::Kept));
    assert_eq!(files.get(&file()), Some(turned_off));
}

#[test]
fn a_start_keeps_an_entry_naming_this_program_or_one_it_cannot_read() {
    let files = MemoryFiles::default();
    let item = item(&files, app(IMAGE));
    assert_eq!(item.refresh(&|_| Ok(false)), Ok(Refreshed::Kept));
    assert!(files.is_empty(), "a start with no entry writes none");

    item.set(true).expect("on");
    assert_eq!(item.refresh(&|_| Ok(true)), Ok(Refreshed::Kept));

    files.put(&file(), "[Desktop Entry]\nExec=bitwire-desktop --hidden\n");
    assert_eq!(item.refresh(&|_| Ok(false)), Ok(Refreshed::Kept));
    assert_eq!(
        files.get(&file()).as_deref(),
        Some("[Desktop Entry]\nExec=bitwire-desktop --hidden\n")
    );
}

/// A program the start cannot look at (a stat error) is not gone.
#[test]
fn a_start_keeps_an_entry_whose_program_it_cannot_look_at() {
    let files = MemoryFiles::default();
    let written = entry("Bitwire", Path::new(IMAGE)).expect("an entry");
    files.put(&file(), &written);

    let unknown = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));

    assert_eq!(item(&files, app(MOVED)).refresh(&unknown), Ok(Refreshed::Kept));
    assert_eq!(files.get(&file()), Some(written));
}
