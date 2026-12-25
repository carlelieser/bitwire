//! A start's arguments that name another host, a drive-relative name, or a
//! name that was not Unicode: none is opened. The drive types are a fake's,
//! so the Windows rules run on every system.

use bitwire_desktop::opened;

/// Drive `Z:` is a network drive; the others are this machine's.
fn is_remote_drive(letter: char) -> bool {
    letter.eq_ignore_ascii_case(&'z')
}

fn opened_by(argument: &str) -> Vec<String> {
    let given = ["/usr/bin/bitwire-desktop", argument].map(str::to_owned);
    opened::arguments_on(&given, &is_remote_drive)
        .iter()
        .map(|url| url.as_str().to_owned())
        .collect()
}

/// Reading a list on another host could hand it the person's credentials.
#[test]
fn a_network_location_is_not_opened_in_any_spelling() {
    for argument in [
        r"\\server\share\links.txt",
        "//server/share/links.txt",
        r"\\?\UNC\server\share\links.txt",
        r"\\?\unc\server\share\links.txt",
        r"\\.\pipe\bitwire",
        r"\\?\Z:\links.txt",
        r"Z:\links.txt",
        "z:/links.txt",
        "file://server/share/links.txt",
        "file:///Z:/links.txt",
        "file:///z%3A/links.txt",
        "file://localhost/Z:/links.txt",
    ] {
        assert_eq!(opened_by(argument), Vec::<String>::new(), "{argument}");
    }
}

/// On Windows each of these is an absolute path, which no other system
/// parses, so the rule itself is checked here, on every system.
#[test]
fn each_spelling_of_another_host_is_a_network_location_and_this_machines_is_not() {
    for argument in [
        r"\\server\share\links.txt",
        r"\\?\UNC\server\share\links.txt",
        r"\\.\pipe\bitwire",
        r"\\?\Z:\links.txt",
        r"\\?\Volume{0}\links.txt",
        r"Z:\links.txt",
        "file://server/share/links.txt",
        "file:///Z:/links.txt",
    ] {
        assert!(
            opened::is_network_location(argument, &is_remote_drive),
            "{argument}"
        );
    }
    for argument in [
        r"C:\links.txt",
        r"\\?\C:\links.txt",
        "/home/links.txt",
        "file:///C:/links.txt",
        "https://server/links.txt",
    ] {
        assert!(
            !opened::is_network_location(argument, &is_remote_drive),
            "{argument}"
        );
    }
}

/// The URL standard reads the extra slashes away: what is left names no
/// host, a local path that on Windows is no file at all.
#[test]
fn a_file_link_with_extra_slashes_names_no_host() {
    assert_eq!(
        opened_by("file:////server/share/links.txt"),
        ["file:///server/share/links.txt"]
    );
}

#[test]
fn a_file_link_on_this_machine_is_opened() {
    assert_eq!(opened_by("file:///C:/links.txt"), ["file:///C:/links.txt"]);
    assert_eq!(
        opened_by("file://localhost/home/links.txt"),
        ["file:///home/links.txt"]
    );
}

/// `C:foo` is a file relative to a drive's own folder, not a link.
#[test]
fn a_drive_relative_name_is_not_a_link() {
    for argument in ["C:foo", "c:notes.txt"] {
        assert_eq!(opened_by(argument), Vec::<String>::new(), "{argument}");
    }
    assert_eq!(opened_by("ab:c"), ["ab:c"]);
}

/// The start reads its arguments with U+FFFD for what is not Unicode, a
/// name no file has.
#[cfg(unix)]
#[test]
fn a_name_that_was_not_unicode_is_not_opened() {
    use std::os::unix::ffi::OsStrExt as _;

    let read = std::ffi::OsStr::from_bytes(b"/tmp/caf\xe9.txt").to_string_lossy();

    assert_eq!(opened_by(&read), Vec::<String>::new());
    assert_eq!(opened_by("/tmp/caf\u{e9}.txt"), ["file:///tmp/caf%C3%A9.txt"]);
}
