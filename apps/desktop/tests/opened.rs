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
