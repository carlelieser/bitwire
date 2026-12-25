//! Windows long paths, as text: pure, so on every system.

use bw_private::{NotAbsolute, verbatim};

fn prefixed(path: &str) -> String {
    verbatim(path).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_drive_path_is_prefixed() {
    assert_eq!(prefixed(r"C:\Users\me\data"), r"\\?\C:\Users\me\data");
    assert_eq!(prefixed(r"d:\"), r"\\?\d:\");
}

#[test]
fn a_path_over_260_characters_is_prefixed_whole() {
    let long = format!(r"C:\Users\me\{}\data", "a".repeat(300));

    let made = prefixed(&long);

    assert_eq!(made, format!(r"\\?\{long}"));
    assert!(made.len() > 260);
}

#[test]
fn a_share_path_is_prefixed_as_a_share() {
    assert_eq!(
        prefixed(r"\\server\share\Bitwire\data"),
        r"\\?\UNC\server\share\Bitwire\data"
    );
    assert_eq!(prefixed(r"\\server\share"), r"\\?\UNC\server\share");
}

#[test]
fn separators_dots_and_parents_are_resolved_first() {
    assert_eq!(prefixed("C:/Users/me/data"), r"\\?\C:\Users\me\data");
    assert_eq!(prefixed(r"C:\Users\me\.\old\..\data\"), r"\\?\C:\Users\me\data");
    assert_eq!(prefixed(r"C:\Users\\me\data"), r"\\?\C:\Users\me\data");
    assert_eq!(
        prefixed(r"C:\..\data"),
        r"\\?\C:\data",
        "a drive's root has no parent"
    );
    assert_eq!(prefixed(r"\\server\share\a\..\..\b"), r"\\?\UNC\server\share\b");
    assert_eq!(prefixed("//server/share/a/./b"), r"\\?\UNC\server\share\a\b");
}

#[test]
fn a_prefixed_path_is_left_alone() {
    for path in [r"\\?\C:\a\..\b", r"\\?\UNC\server\share\a", r"\\.\pipe\bitwire"] {
        assert_eq!(prefixed(path), path);
    }
}

#[test]
fn a_path_without_a_drive_or_a_share_is_refused() {
    for path in [
        r"data\rpc.token",
        "C:data",
        r"\data",
        r"\\server",
        r"\\server\",
        "",
    ] {
        assert_eq!(verbatim(path), Err(NotAbsolute(path.to_owned())), "{path}");
    }
}
