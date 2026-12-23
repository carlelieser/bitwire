//! A torrent's paths never leave the job's folder, never clash on any
//! volume, and never name a device, a stream, or a link.

use std::collections::HashSet;

use bw_core::torrent::{Layout, clean_component};
use proptest::prelude::*;

/// Each path cleaned and placed below the folder `t`, in order; a path
/// that cleans to nothing is left out, as a torrent holding one is refused.
fn layout(paths: &[&[&str]]) -> Vec<Vec<String>> {
    let mut layout = Layout::default();
    paths
        .iter()
        .filter_map(|path| {
            let cleaned: Vec<String> = path
                .iter()
                .filter_map(|component| clean_component(component.as_bytes()))
                .collect();
            let full: Vec<String> = std::iter::once("t".to_owned()).chain(cleaned).collect();
            (full.len() > 1).then(|| layout.place(&full))
        })
        .collect()
}

fn joined(paths: &[&[&str]]) -> Vec<String> {
    layout(paths).iter().map(|path| path.join("/")).collect()
}

#[test]
fn parent_and_absolute_components_never_climb_out() {
    let paths = joined(&[&["..", "..", "etc", "passwd"], &["/", "abs"], &[".", "x"]]);
    assert_eq!(paths, ["t/etc/passwd", "t/_/abs", "t/x"]);
}

#[test]
fn separators_and_windows_reserved_characters_become_underscores() {
    let paths = joined(&[&["a/b\\c"], &["data:stream"], &["what?<>|*\""]]);
    assert_eq!(paths, ["t/a_b_c", "t/data_stream", "t/what______"]);
}

#[test]
fn device_names_control_and_bidi_characters_are_made_safe() {
    let paths = joined(&[&["CON"], &["nul.txt"], &["evil\u{202e}txt.exe"], &["tab\tname"]]);
    assert_eq!(paths, ["t/_CON", "t/_nul.txt", "t/eviltxt.exe", "t/tabname"]);
}

#[test]
fn a_component_that_names_nothing_is_left_out() {
    for nothing in ["", ".", "..", "  ", " .. "] {
        assert_eq!(clean_component(nothing.as_bytes()), None, "{nothing:?}");
    }
    assert_eq!(
        clean_component(b"\xff\xfeok").as_deref(),
        Some("\u{fffd}\u{fffd}ok")
    );
}

#[test]
fn names_that_fold_alike_are_numbered_and_folders_merge() {
    let paths = joined(&[
        &["README"],
        &["readme"],
        &["Docs", "a"],
        &["docs", "b"],
        &["re\u{301}sume\u{301}.pdf"],
        &["résumé.pdf"],
    ]);
    let expected = [
        "t/README",
        "t/readme (1)",
        "t/Docs/a",
        "t/Docs/b",
        "t/résumé.pdf",
        "t/résumé (1).pdf",
    ];
    assert_eq!(paths, expected);
}

#[test]
fn a_file_and_a_folder_of_one_name_both_keep_their_files() {
    let paths = joined(&[&["x"], &["x", "inside"], &["x", "inside"]]);
    assert_eq!(paths, ["t/x", "t/x (1)/inside", "t/x (1)/inside (1)"]);
}

#[test]
fn a_hundred_thousand_files_of_one_name_lay_out_uniquely() {
    let same: Vec<&[&str]> = vec![&["same.txt"]; 100_001];
    let unique: HashSet<String> = joined(&same).into_iter().collect();
    assert_eq!(unique.len(), 100_001);
    assert!(unique.contains("t/same (100000).txt"));
}

fn component() -> impl Strategy<Value = String> {
    proptest::sample::select(vec![
        "a", "A", "..", ".", "", "CON", "x:y", "b/c", "é", "e\u{301}", "dir", "DIR", " ", "f.txt",
    ])
    .prop_map(str::to_owned)
}

fn torrent_paths() -> impl Strategy<Value = Vec<Vec<String>>> {
    proptest::collection::vec(proptest::collection::vec(component(), 1..4), 1..12)
}

fn folded(path: &[String]) -> String {
    use unicode_normalization::UnicodeNormalization;
    path.join("/").nfc().collect::<String>().to_lowercase()
}

proptest! {
    #[test]
    fn every_layout_is_unique_and_stays_inside_the_folder(paths in torrent_paths()) {
        let given: Vec<Vec<&str>> = paths.iter().map(|path| path.iter().map(String::as_str).collect()).collect();
        let given: Vec<&[&str]> = given.iter().map(Vec::as_slice).collect();
        let placed = layout(&given);
        let keys: HashSet<String> = placed.iter().map(|path| folded(path)).collect();
        prop_assert_eq!(keys.len(), placed.len(), "two files share a name: {:?}", placed);
        for path in &placed {
            prop_assert_eq!(path[0].as_str(), "t");
            let is_safe = path.iter().all(|part| !matches!(part.as_str(), "" | "." | ".."));
            let has_reserved = path.iter().any(|part| part.contains(['/', '\\', ':']));
            prop_assert!(is_safe && !has_reserved, "unsafe path {:?}", path);
            let folders: Vec<String> = (1..path.len()).map(|end| folded(&path[..end])).collect();
            prop_assert!(folders.iter().all(|folder| !keys.contains(folder)), "a file is a folder: {:?}", path);
        }
    }
}
