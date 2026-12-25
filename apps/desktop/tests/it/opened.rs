//! What the system hands the app to open, as text for the add dialog.

use std::path::PathBuf;

use bitwire_desktop::opened;
use tauri::Url;

fn url(text: &str) -> Url {
    Url::parse(text).expect("url")
}

fn file(name: &str) -> (PathBuf, Url) {
    let path = std::env::temp_dir().join(name);
    let url = Url::from_file_path(&path).expect("file url");
    (path, url)
}

#[test]
fn links_stay_links_and_a_list_is_read() {
    let (_, list) = file("links.txt");

    let text = opened::text(&[url("https://a.example/big.iso"), list], |_| {
        Some("https://a.example/one\nhttps://a.example/two\n".to_owned())
    });

    assert_eq!(
        text,
        "https://a.example/big.iso\nhttps://a.example/one\nhttps://a.example/two\n"
    );
}

#[test]
fn other_files_go_in_as_their_path() {
    let ((torrent, torrent_url), (notes, notes_url)) = (file("a.torrent"), file("notes.txt"));

    let text = opened::text(&[torrent_url, notes_url], |_| None);

    assert_eq!(text, format!("{}\n{}", torrent.display(), notes.display()));
}

#[test]
fn only_a_list_is_read() {
    let (torrent, torrent_url) = file("a.torrent");

    let text = opened::text(&[torrent_url], |_| Some("d8:announce".to_owned()));

    assert_eq!(text, torrent.display().to_string());
}

#[test]
fn a_list_that_cannot_be_read_goes_in_as_its_path() {
    let (path, list) = file("links.txt");

    assert_eq!(opened::text(&[list], |_| None), path.display().to_string());
}

#[test]
fn the_app_s_own_links_are_left_to_the_deep_link_handler() {
    assert_eq!(opened::text(&[url("bitwire://add?url=x")], |_| None), "");
}

/// A start's arguments as the system gives them, the program first.
fn start(given: &[&str]) -> Vec<String> {
    std::iter::once("/usr/bin/bitwire-desktop")
        .chain(given.iter().copied())
        .map(str::to_owned)
        .collect()
}

fn opened_by(given: &[String]) -> Vec<String> {
    opened::arguments(given)
        .iter()
        .map(|url| url.as_str().to_owned())
        .collect()
}

#[test]
fn an_absolute_path_is_opened_as_its_file_and_a_link_as_it_is() {
    let (path, url) = file("qa-notes.bin");
    let given = start(&[
        &path.display().to_string(),
        "https://a.example/one.iso",
        "magnet:?xt=urn:btih:abc",
    ]);

    assert_eq!(
        opened_by(&given),
        [
            url.as_str(),
            "https://a.example/one.iso",
            "magnet:?xt=urn:btih:abc"
        ]
    );
}

#[test]
fn the_program_flags_and_anything_else_are_not_opened() {
    let given = start(&[
        "--hidden",
        "--activation-token=t",
        "relative.txt",
        "~/links.txt",
        "-psn_0_1",
    ]);

    assert_eq!(opened_by(&given), Vec::<String>::new());
}

#[test]
fn an_argument_longer_than_the_limit_is_not_opened() {
    let at_limit = format!("https://a.example/{}", "a".repeat(opened::ARGUMENT_LIMIT - 18));
    let over = format!("{at_limit}a");

    assert_eq!(opened_by(&start(&[&at_limit, &over])), [at_limit]);
}

/// A bare `--` ends the shell's flags: it goes, and what follows is opened
/// by the same rules.
#[test]
fn what_follows_a_bare_double_dash_is_opened_by_the_same_rules() {
    let (path, url) = file("qa-notes.bin");
    let given = start(&[
        "--hidden",
        "--",
        "https://a.example/one.iso",
        "relative.txt",
        &path.display().to_string(),
    ]);

    assert_eq!(opened_by(&given), ["https://a.example/one.iso", url.as_str()]);
}
