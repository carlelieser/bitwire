//! The names Windows reads as devices in any folder, and the names of files
//! on another host the person is told about: both rules run on every system.

use bitwire_desktop::opened;

/// Drive `Z:` is a network drive; the others are this machine's.
fn is_refused_drive(letter: char) -> bool {
    letter.eq_ignore_ascii_case(&'z')
}

fn start(given: &[&str]) -> Vec<String> {
    std::iter::once("/usr/bin/bitwire-desktop")
        .chain(given.iter().copied())
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_devices_name_is_one_in_any_case_with_any_extension_and_trailing_dots_or_spaces() {
    for path in [
        r"C:\Users\p\Downloads\COM1.txt",
        "/home/p/nul.txt",
        "aux",
        "Con.tar.gz",
        "PRN. .",
        "lpt9 .txt",
        "COM\u{b9}.txt",
        "conin$.txt",
        "CONOUT$",
    ] {
        assert!(opened::is_device_name(path), "{path}");
    }
    for path in [
        "COM10.txt",
        "console.txt",
        "nul-links.txt",
        r"C:\NUL\links.txt",
        "LPT.txt",
    ] {
        assert!(!opened::is_device_name(path), "{path}");
    }
}

/// Refused before anything opens it, as a path or as a `file:` link. The
/// paths are this system's own form.
#[cfg(unix)]
#[test]
fn an_argument_with_a_devices_name_is_not_opened() {
    let given = start(&[
        "/home/p/Downloads/COM1.txt",
        "file:///C:/Users/p/aux.txt",
        "/home/p/links.txt",
    ]);

    let opened = opened::arguments_on(&given, &is_refused_drive);

    assert_eq!(
        opened.iter().map(|url| url.as_str()).collect::<Vec<_>>(),
        ["file:///home/p/links.txt"]
    );
}

/// Never the host, the share, or a folder: those are someone else's.
#[test]
fn a_file_on_another_host_is_named_by_its_last_component_only() {
    for (argument, name) in [
        (r"\\server\share\folder\links.txt", "links.txt"),
        ("//server/share/links.txt", "links.txt"),
        (r"\\?\UNC\server\share\links.txt", "links.txt"),
        (r"\\?\Z:\folder\links.txt", "links.txt"),
        (r"Z:\links.txt", "links.txt"),
        ("file://server/share/My%20links.txt", "My links.txt"),
        ("file:///Z:/links.txt", "links.txt"),
    ] {
        assert_eq!(
            opened::network_file_name(argument, &is_refused_drive).as_deref(),
            Some(name),
            "{argument}"
        );
    }
}

#[test]
fn a_share_a_device_or_a_local_file_names_no_file_on_another_host() {
    for argument in [
        r"\\server\share",
        r"\\server\share\",
        "file://server/share",
        r"\\.\pipe\bitwire",
        r"\\?\Volume{0}\links.txt",
        r"C:\links.txt",
        "/home/p/links.txt",
        "https://a.example/links.txt",
    ] {
        assert_eq!(
            opened::network_file_name(argument, &is_refused_drive),
            None,
            "{argument}"
        );
    }
}

/// One name per file on another host, after the shell's flags.
#[test]
fn a_starts_names_are_its_files_on_another_host() {
    let given = start(&[
        "--hidden",
        r"\\server\share\one.txt",
        "https://a.example/two.iso",
        "--",
        r"Z:\three.txt",
    ]);

    assert_eq!(
        opened::refused_names_on(&given, &is_refused_drive),
        ["one.txt", "three.txt"]
    );
}
