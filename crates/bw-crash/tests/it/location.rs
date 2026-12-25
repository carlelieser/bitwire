//! Which places a report names (ARCHITECTURE §12.2): a file of Bitwire's
//! source by its relative path, written with `/`; never a folder of the
//! build machine or of the person.

use bw_crash::Location;

#[test]
fn only_a_relative_path_of_plain_names_is_kept() {
    let cases: &[(&str, Option<&str>)] = &[
        ("crates/bw-app/src/a.rs", Some("crates/bw-app/src/a.rs")),
        ("bins/bitwired/src/main.rs", Some("bins/bitwired/src/main.rs")),
        ("/home/u/.cargo/registry/src/x/lib.rs", None),
        ("~/.cargo/registry/src/x/lib.rs", None),
        ("/rustc/abc/library/core/src/option.rs", None),
        ("../outside/src/lib.rs", None),
        ("./crates/bw-app/src/a.rs", None),
        ("crates/../../x.rs", None),
        ("C:\\Users\\u\\.cargo\\registry\\x.rs", None),
        ("C:/Users/u/x.rs", None),
        ("\\\\?\\C:\\x.rs", None),
        ("", None),
    ];
    for (file, kept) in cases {
        let written = Location::in_source(file, 7).map(|location| (location.file, location.line));
        assert_eq!(written, kept.map(|file| (file.to_owned(), 7)), "{file}");
    }
}

#[cfg(windows)]
#[test]
fn a_windows_build_writes_its_path_with_slashes() {
    let written =
        Location::in_source("crates\\bw-crash\\tests\\it\\support.rs", 3).map(|location| location.file);
    assert_eq!(written.as_deref(), Some("crates/bw-crash/tests/it/support.rs"));
}
