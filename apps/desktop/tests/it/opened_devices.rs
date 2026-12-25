//! The names Windows reads as devices in any folder, which only Windows
//! refuses, and the names of files on another host the person is told
//! about: both rules' tests run on every system.

use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::opened;
use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};
use bw_testkit::fakes::FakeDrives;

/// Drive `Z:` is a network drive; the others are this machine's.
fn drives() -> FakeDrives {
    FakeDrives::default().with('Z', DriveKind::Remote)
}

/// `Z:` as [`drives`] has it, counting each time it is asked.
#[derive(Default)]
struct CountedDrives(AtomicUsize);

impl DrivesPort for CountedDrives {
    fn kind(&self, drive: DriveLetter) -> DriveKind {
        self.0.fetch_add(1, Ordering::SeqCst);
        drives().kind(drive)
    }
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

/// Windows refuses a device's name, and a colon anywhere in the name, which
/// names a stream or a device (`NUL:.txt`).
#[test]
fn windows_refuses_a_devices_name_and_a_colon_anywhere_in_the_name() {
    for path in [
        r"C:\Users\p\COM1.txt",
        "file:///C:/Users/p/aux.torrent",
        r"C:\Users\p\NUL:.txt",
        r"C:\Users\p\COM1:.txt",
        r"C:\Users\p\links.txt:hidden",
        "/C:/Users/p/a:b.txt",
    ] {
        assert!(opened::is_windows_refused_name(path), "{path}");
    }
    for path in [
        r"C:\Users\p\links.txt",
        "/C:/Users/p/aux-links.txt",
        r"C:\NUL\a.txt",
    ] {
        assert!(!opened::is_windows_refused_name(path), "{path}");
    }
}

/// On Linux and macOS these are ordinary names, so they open. The paths
/// are this system's own form.
#[cfg(not(windows))]
#[test]
fn a_file_with_a_windows_device_name_opens_off_windows() {
    let given = start(&[
        "/home/p/aux.torrent",
        "/home/p/Downloads/COM1.txt",
        "file:///home/p/con.metalink",
        "/home/p/a:b.txt",
    ]);

    let opened = opened::arguments_on(&given, &drives());

    assert_eq!(
        opened.iter().map(|url| url.as_str()).collect::<Vec<_>>(),
        [
            "file:///home/p/aux.torrent",
            "file:///home/p/Downloads/COM1.txt",
            "file:///home/p/con.metalink",
            "file:///home/p/a:b.txt"
        ]
    );
}

/// Each drive letter is asked about once however many lines name it, since
/// on Windows each answer is a call to the system. The lists' paths are
/// this system's own form.
#[cfg(not(windows))]
#[test]
fn a_starts_lists_ask_about_each_drive_once() {
    let asked = CountedDrives::default();
    let lists = [r"Z:\a.iso", r"z:\b.iso", r"C:\c.iso", r"C:\d.iso"].join("\n");
    let urls: [tauri::Url; 2] =
        ["file:///home/p/one.txt", "file:///home/p/two.txt"].map(|url| url.parse().expect("url"));

    let read = opened::start_text_on(&urls, |_| Some(lists.clone()), &asked);

    assert_eq!(
        (
            read.text.as_str(),
            read.network_lines,
            asked.0.load(Ordering::SeqCst)
        ),
        ("C:\\c.iso\nC:\\d.iso\nC:\\c.iso\nC:\\d.iso", 4, 2)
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
        ("file://otherhost/x.torrent", "x.torrent"),
        ("file://otherhost/a/b/links.txt", "links.txt"),
        ("file:///Z:/links.txt", "links.txt"),
    ] {
        assert_eq!(
            opened::network_file_name(argument, &drives()).as_deref(),
            Some(name),
            "{argument}"
        );
    }
}

/// P-140: the last path segment, a file or a share; with no segment at all,
/// the host.
#[test]
fn a_file_link_names_its_last_segment_or_else_its_host() {
    for (argument, name) in [
        ("file://server/share", "share"),
        ("file://server/a/b.torrent", "b.torrent"),
        ("file://server/", "server"),
        ("file://server", "server"),
    ] {
        assert_eq!(
            opened::network_file_name(argument, &drives()).as_deref(),
            Some(name),
            "{argument}"
        );
    }
}

/// P-159: a name that doesn't decode cleanly is never shown, with U+FFFD or
/// otherwise: the file has no name to give, which is the empty one.
#[test]
fn a_file_link_whose_name_does_not_decode_cleanly_gives_no_name() {
    for argument in [
        "file://host/a%FF.txt",
        "file://host/folder/a%FF.txt",
        "file://host/%EF%BF%BD.txt",
        "file:///Z:/a%FF.txt",
    ] {
        assert_eq!(
            opened::network_file_name(argument, &drives()).as_deref(),
            Some(""),
            "{argument}"
        );
    }
}

/// P-159: a bad byte in a folder above the file doesn't touch its own name.
#[test]
fn a_file_link_whose_name_decodes_cleanly_keeps_it_under_a_folder_that_does_not() {
    assert_eq!(
        opened::network_file_name("file://host/a%FF/links.txt", &drives()).as_deref(),
        Some("links.txt")
    );
}

/// P-159: the start's toast takes the empty name as "a file passed to Bitwire".
#[test]
fn a_starts_names_give_the_empty_one_for_a_name_that_does_not_decode_cleanly() {
    let given = start(&["file://host/a%FF.txt", r"\\server\share\one.txt"]);

    assert_eq!(
        opened::refused_names_on(&given, &drives()),
        ["", "one.txt"]
    );
}

#[test]
fn a_share_a_device_or_a_local_file_names_no_file_on_another_host() {
    for argument in [
        r"\\server\share",
        r"\\server\share\",
        r"\\.\pipe\bitwire",
        r"\\?\Volume{0}\links.txt",
        r"C:\links.txt",
        "/home/p/links.txt",
        "https://a.example/links.txt",
    ] {
        assert_eq!(opened::network_file_name(argument, &drives()), None, "{argument}");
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
        opened::refused_names_on(&given, &drives()),
        ["one.txt", "three.txt"]
    );
}
