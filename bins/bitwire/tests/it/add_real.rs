//! `add` against the real engine, into a paused queue so nothing starts:
//! the rows it sends are ones the engine takes, and each id it prints is
//! one that resolves to its own download (ARCHITECTURE A-95).

use crate::support::{Running, Setup};
use bw_core::ids::QueueId;
use bw_core::ports::{QueueRecord, StateWrite};

async fn engine() -> Running {
    let queue = QueueRecord {
        id: QueueId::from_parts(7, 1),
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        is_paused: true,
        position: 5,
        download_limit: None,
    };
    Running::start_with(Setup::default(), vec![StateWrite::PutQueue(queue)]).await
}

/// The id of each `Added` line.
fn ids(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|line| line.strip_prefix("Added ")?.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn two_links_added_in_one_call_print_ids_that_each_resolve_to_their_own_download() {
    let server = engine().await;
    let links = ["https://example.com/a.iso", "https://example.com/b.iso"];

    let added = server
        .bitwire(&["add", links[0], links[1], "--queue", "night"])
        .await;

    assert_eq!(added.code, 0, "{}", added.err);
    let ids = ids(&added.out);
    assert_eq!(ids.len(), 2, "{}", added.out);
    assert!(
        added.out.lines().all(|line| line.ends_with("  [Night]")),
        "{}",
        added.out
    );
    for (id, link) in ids.iter().zip(links) {
        let shown = server.bitwire(&["show", id]).await;
        assert_eq!(shown.code, 0, "{id}: {}", shown.err);
        assert!(shown.out.contains(link), "{id}: {}", shown.out);
    }
    server.stop().await;
}

#[tokio::test]
async fn a_link_added_again_with_its_duplicate_skipped_says_so() {
    let server = engine().await;
    let link = "https://example.com/a.iso";

    let first = server.bitwire(&["add", link, "--queue", "night"]).await;
    let again = server.bitwire(&["add", link]).await;

    assert_eq!(first.code, 0, "{}", first.err);
    let id = &ids(&first.out)[0];
    assert_eq!(
        (again.code, again.out.as_str(), again.err.as_str()),
        (0, format!("Skipped a.iso (already {id})\n").as_str(), "")
    );
    server.stop().await;
}
