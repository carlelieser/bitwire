//! Into a paused queue, so nothing starts.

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

fn names(out: &str) -> Vec<&str> {
    out.lines()
        .filter_map(|line| line.strip_prefix("Added ")?.split_whitespace().nth(1))
        .collect()
}

#[tokio::test]
async fn a_call_that_adds_more_than_the_engine_lists_prints_every_id_in_the_order_of_its_links() {
    let server = engine().await;
    let links: Vec<String> = (0..1_203)
        .map(|n| format!("https://example.com/f{n:04}.iso"))
        .collect();
    let args: Vec<&str> = ["add", "--queue", "night"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let added = server.bitwire(&args).await;

    assert_eq!((added.code, added.err.as_str()), (0, ""));
    let expected: Vec<String> = (0..1_203).map(|n| format!("f{n:04}.iso")).collect();
    assert_eq!(names(&added.out), expected);
    let ids = ids(&added.out);
    let last = server.bitwire(&["show", &ids[1_202]]).await;
    assert!(last.out.contains(&links[1_202]), "{}", last.out);
    server.stop().await;
}

#[tokio::test]
async fn adding_more_than_a_thousand_duplicates_prints_a_line_for_each() {
    let server = engine().await;
    let links: Vec<String> = (0..1_203)
        .map(|n| format!("https://example.com/dup{n:04}.iso"))
        .collect();
    let args: Vec<&str> = ["add", "--queue", "night"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let added = server.bitwire(&args).await;
    assert_eq!((added.code, added.err.as_str()), (0, ""));
    let original_ids = ids(&added.out);
    assert_eq!(original_ids.len(), 1_203, "{}", added.out);

    let again = server.bitwire(&args).await;

    assert_eq!((again.code, again.err.as_str()), (0, ""));
    let skipped: Vec<String> = again
        .out
        .lines()
        .filter_map(|line| {
            line.strip_prefix("Skipped ")?
                .rsplit_once("(already ")?
                .1
                .strip_suffix(')')
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(skipped.len(), 1_203, "{}", again.out);
    for (shown, original) in skipped.iter().zip(&original_ids) {
        assert!(
            original.starts_with(shown.as_str()),
            "{shown} is not a prefix of {original}"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn links_so_long_that_the_engine_lists_fewer_than_a_thousand_print_every_id() {
    let server = engine().await;
    let padding = "x".repeat(60_000);
    let links: Vec<String> = (0..150)
        .map(|n| format!("https://example.com/{padding}/f{n:03}.iso"))
        .collect();
    let args: Vec<&str> = ["add", "--queue", "night"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let added = server.bitwire(&args).await;

    assert_eq!((added.code, added.err.as_str()), (0, ""));
    let expected: Vec<String> = (0..150).map(|n| format!("f{n:03}.iso")).collect();
    assert_eq!(names(&added.out), expected);
    server.stop().await;
}
