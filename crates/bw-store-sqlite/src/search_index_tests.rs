//! A stored link that no longer decodes fails the search words with a
//! fixed text: the link is a job's, and SQLite gives this text as the
//! failing statement's error (A-76, A-123 S5).

use rusqlite::Connection;

use crate::search_index::register;

const SENTINEL: &str = "S3NT1NEL";

#[test]
fn a_stored_link_that_does_not_decode_is_never_quoted() {
    let connection = Connection::open_in_memory().expect("open");
    register(&connection).expect("register");

    let error = connection
        .query_row(
            "SELECT bw_search_words('name', ?1)",
            [format!("magnet:?dn={SENTINEL}")],
            |row| row.get::<_, String>(0),
        )
        .expect_err("the link does not decode");

    let text = error.to_string();
    assert!(!text.contains(SENTINEL), "{text}");
    assert!(text.contains("jobs.input"), "{text}");
}
