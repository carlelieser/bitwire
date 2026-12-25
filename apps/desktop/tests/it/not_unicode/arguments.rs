//! U4, U5, U6: a start's arguments and working folder as the shell reads
//! them, and which of them it counts as files whose path isn't valid text.

use std::ffi::OsString;

use bitwire_desktop::opened::{
    NOT_UNICODE, against_folder, argument_text, arguments, refused_names, unreadable_count,
};

use super::{absolute, not_text};

const START: &str = "/usr/bin/bitwire-desktop";
const LINK: &str = "https://a.example/one.iso";

fn owned(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|argument| (*argument).to_owned()).collect()
}

fn third() -> String {
    absolute("three.torrent")
}

#[test]
fn an_argument_that_isnt_valid_text_stands_without_its_text() {
    assert_eq!(argument_text(not_text()), NOT_UNICODE);
}

#[test]
fn an_argument_that_is_valid_text_is_read_unchanged() {
    for text in ["/Users/ada/Téléchargements/日本.torrent", "--hidden", LINK] {
        assert_eq!(argument_text(OsString::from(text)), text);
    }
}

/// The shell's own flags, and what an argument holds otherwise, play no part.
#[test]
fn each_file_whose_path_isnt_valid_text_is_counted() {
    let (two, third, after) = (
        absolute("two\u{FFFD}.torrent"),
        third(),
        absolute("after\u{FFFD}"),
    );
    let argv = owned(&[
        START,
        NOT_UNICODE,
        &two,
        &third,
        LINK,
        "--flag\u{FFFD}",
        "--",
        &after,
    ]);

    assert_eq!(unreadable_count(&argv), 3);
    assert_eq!(unreadable_count(&owned(&[START, &third, LINK])), 0);
}

#[test]
fn a_file_whose_path_isnt_valid_text_is_neither_opened_nor_named() {
    let argv = owned(&[START, NOT_UNICODE, "\\\\server\\share\\a\u{FFFD}.txt"]);

    assert!(arguments(&argv).is_empty());
    assert_eq!(refused_names(&argv), Vec::<String>::new());
    assert_eq!(unreadable_count(&argv), 2);
}

/// U5: what would be read against the folder isn't, and the rest goes on.
#[test]
fn relative_arguments_stand_without_their_text_against_a_folder_that_isnt_valid_text() {
    let third = third();
    let argv = owned(&[START, "film.torrent", &third, LINK, "--hidden", "sub/notes.iso"]);

    assert_eq!(
        against_folder(argv, NOT_UNICODE),
        owned(&[START, NOT_UNICODE, &third, LINK, "--hidden", NOT_UNICODE])
    );
}

#[test]
fn arguments_against_a_folder_that_is_valid_text_stay_as_given() {
    let argv = owned(&[START, "film.torrent", &third(), LINK]);

    assert_eq!(against_folder(argv.clone(), "/home/ada/Téléchargements"), argv);
}
