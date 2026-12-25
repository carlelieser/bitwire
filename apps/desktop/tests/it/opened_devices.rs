//! The names Windows reads as devices in any folder: the rule runs on every
//! system.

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
