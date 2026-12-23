//! Where published checksums are looked for, and how their files are read.

use bw_core::checksum::{Algorithm, ChecksumOrigin};
use bw_core::sidecar::{SIDECARS, Sidecar, file_name};
use url::Url;

const HEX: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const OTHER: &str = "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae";

fn suffix() -> &'static Sidecar {
    &SIDECARS[0]
}

fn list() -> &'static Sidecar {
    &SIDECARS[1]
}

fn url(text: &str) -> Url {
    Url::parse(text).expect("url")
}

fn read(sidecar: &Sidecar, text: &str, name: &str) -> Option<String> {
    let checksum = sidecar.read(text, name)?;
    assert_eq!(checksum.algorithm, Algorithm::Sha256);
    assert_eq!(checksum.origin, ChecksumOrigin::Sidecar);
    Some(checksum.expected.to_hex())
}

#[test]
fn a_sibling_drops_the_query_and_fragment() {
    let download = url("https://example.com/pub/tool.tar.gz?token=1#top");

    let sibling = suffix().url_for(&download).map(String::from);
    let listed = list().url_for(&download).map(String::from);

    assert_eq!(
        sibling.as_deref(),
        Some("https://example.com/pub/tool.tar.gz.sha256")
    );
    assert_eq!(listed.as_deref(), Some("https://example.com/pub/SHA256SUMS"));
}

#[test]
fn a_url_without_a_file_name_has_no_sidecar() {
    let folder = url("https://example.com/pub/");

    assert_eq!(suffix().url_for(&folder), None);
    assert_eq!(list().url_for(&folder), None);
}

#[test]
fn the_file_name_is_percent_decoded() {
    let download = url("https://example.com/pub/my%20tool.zip");

    assert_eq!(file_name(&download).as_deref(), Some("my tool.zip"));
}

#[test]
fn a_sibling_may_hold_the_bare_digest() {
    assert_eq!(
        read(suffix(), &format!("{HEX}\n"), "tool.zip").as_deref(),
        Some(HEX)
    );
}

#[test]
fn a_sibling_whose_one_entry_names_another_file_says_nothing() {
    let text = format!("{HEX}  renamed-on-the-server.zip\n");

    assert_eq!(read(suffix(), &text, "tool.zip"), None);
    assert_eq!(
        read(suffix(), &format!("{HEX}  tool.zip\n"), "tool.zip").as_deref(),
        Some(HEX)
    );
}

#[test]
fn entries_for_the_file_that_disagree_say_nothing() {
    let text = format!("{HEX}  tool.zip\n{OTHER}  tool.zip\n");
    let agreeing = format!("{HEX}  tool.zip\nSHA256 (tool.zip) = {}\n", HEX.to_uppercase());

    assert_eq!(read(list(), &text, "tool.zip"), None);
    assert_eq!(read(suffix(), &text, "tool.zip"), None);
    assert_eq!(read(list(), &agreeing, "tool.zip").as_deref(), Some(HEX));
}

#[test]
fn a_bsd_line_counts_only_with_the_sidecars_algorithm() {
    let text = format!("SHA512t256 (tool.zip) = {HEX}\nSHA3-256 (tool.zip) = {OTHER}\n");

    assert_eq!(read(list(), &text, "tool.zip"), None);
}

#[test]
fn lines_ending_in_crlf_are_read() {
    let text = format!("{OTHER}  other.zip\r\n{HEX} *tool.zip\r\n");
    let bsd = format!("SHA256 (tool.zip) = {HEX}\r\n");

    assert_eq!(read(list(), &text, "tool.zip").as_deref(), Some(HEX));
    assert_eq!(read(list(), &bsd, "tool.zip").as_deref(), Some(HEX));
    assert_eq!(
        read(suffix(), &format!("{HEX}\r\n"), "tool.zip").as_deref(),
        Some(HEX)
    );
}

#[test]
fn a_list_counts_only_the_entry_for_the_file() {
    let text = format!("# release\n{OTHER}  other.zip\n{HEX} *./tool.zip\n");

    assert_eq!(read(list(), &text, "tool.zip").as_deref(), Some(HEX));
    assert_eq!(read(list(), &format!("{OTHER}  other.zip\n"), "tool.zip"), None);
}

#[test]
fn bsd_lines_are_read_even_with_parentheses_in_the_name() {
    let text = format!("SHA256 (other.zip) = {OTHER}\nSHA256 (tool (1).zip) = {HEX}\n");

    assert_eq!(read(list(), &text, "tool (1).zip").as_deref(), Some(HEX));
}

#[test]
fn a_digest_of_the_wrong_length_is_not_a_checksum() {
    assert_eq!(read(suffix(), "abc123\n", "tool.zip"), None);
    assert_eq!(read(list(), "<html>not found</html>", "tool.zip"), None);
}
