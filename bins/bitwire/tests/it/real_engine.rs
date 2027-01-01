//! So a parameter the engine does not take, or a limit it refuses, fails here
//! and not only against a fake.

use crate::support::{Running, Setup};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobContent, JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, StateWrite};
use serde_json::Value;

const NIGHT: QueueId = QueueId::from_parts(7, 1);

/// Ids whose first characters differ, as ids minted days apart do.
fn id(n: u64) -> JobId {
    JobId::from_parts(n << 40, u128::from(n))
}

fn job(n: u64, name: &str, state: State) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: name.to_owned(),
            ..JobRecord::queued(
                id(n),
                NIGHT,
                Locator::parse(&format!("https://example.com/{name}")).expect("test URL"),
            )
            .source
        },
        status: JobStatus {
            state: state,
            ..JobRecord::queued(
                id(n),
                NIGHT,
                Locator::parse(&format!("https://example.com/{name}")).expect("test URL"),
            )
            .status
        },
        content: JobContent {
            total_bytes: Some(2048),
            completed_bytes: 1024,
            ..JobRecord::queued(
                id(n),
                NIGHT,
                Locator::parse(&format!("https://example.com/{name}")).expect("test URL"),
            )
            .content
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                id(n),
                NIGHT,
                Locator::parse(&format!("https://example.com/{name}")).expect("test URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            id(n),
            NIGHT,
            Locator::parse(&format!("https://example.com/{name}")).expect("test URL"),
        )
    }
}

fn id_of(n: u64) -> String {
    id(n).to_string()
}

async fn engine() -> Running {
    let queue = QueueRecord {
        id: NIGHT,
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        is_paused: false,
        position: 5,
        download_limit: None,
    };
    let writes = vec![
        StateWrite::PutQueue(queue),
        StateWrite::put_job(job(1, "alpha.iso", State::Queued)),
        StateWrite::put_job(job(
            2,
            "beta.iso",
            State::Paused {
                reason: PauseReason::User,
                resume_step: None,
            },
        )),
        StateWrite::put_job(job(3, "gamma.iso", State::Complete)),
        StateWrite::put_job(job(
            4,
            "delta.iso",
            State::Failed(Failure {
                kind: JobErrorKind::Network,
                failed_step: None,
            }),
        )),
    ];
    Running::start_with(Setup::default(), writes).await
}

#[tokio::test]
async fn ls_lists_a_queues_unfinished_jobs_with_ids_that_resolve() {
    let server = engine().await;

    let listed = server.bitwire(&["ls", "--queue", "night"]).await;

    assert_eq!(listed.code, 0, "{}", listed.err);
    assert!(listed.out.contains("alpha.iso"), "{}", listed.out);
    assert!(listed.out.contains("beta.iso"), "{}", listed.out);
    assert!(!listed.out.contains("gamma.iso"), "{}", listed.out);
    let alpha = id_of(1);
    assert!(listed.out.contains(&alpha[..8]), "{}", listed.out);
}

#[tokio::test]
async fn ls_json_with_a_limit_and_all_follows_the_real_engines_paging() {
    let server = engine().await;

    let listed = server.bitwire(&["ls", "--all", "--limit", "2", "--json"]).await;

    assert_eq!(listed.code, 0, "{}", listed.err);
    let document: Value = serde_json::from_str(&listed.out).expect("JSON");
    assert_eq!(document["jobs"].as_array().expect("jobs").len(), 2);
    assert!(document["nextCursor"].is_string(), "{}", listed.out);
    assert!(document["jobs"][0]["idPrefixLength"].is_u64(), "{}", listed.out);
}

#[tokio::test]
async fn show_resolves_a_printed_prefix_and_prints_its_job() {
    let server = engine().await;
    let printed = &id_of(2)[..8];

    let shown = server.bitwire(&["show", printed]).await;

    assert_eq!(shown.code, 0, "{}", shown.err);
    assert!(shown.out.contains("beta.iso"), "{}", shown.out);
    assert!(shown.out.contains("Night"), "{}", shown.out);
    assert!(
        shown.out.contains("https://example.com/beta.iso"),
        "{}",
        shown.out
    );
}

fn short(n: u64) -> String {
    id_of(n)[..8].to_owned()
}

#[tokio::test]
async fn pause_resume_and_retry_change_the_real_engines_jobs() {
    let server = engine().await;

    let paused = server.bitwire(&["pause", &short(1)]).await;
    let resumed = server.bitwire(&["resume", &short(2)]).await;
    let retried = server.bitwire(&["retry", &short(4)]).await;

    assert_eq!(
        paused.out,
        format!("Paused {} alpha.iso\n", short(1)),
        "{}",
        paused.err
    );
    assert_eq!(
        resumed.out,
        format!("Resumed {} beta.iso\n", short(2)),
        "{}",
        resumed.err
    );
    assert_eq!(
        retried.out,
        format!("Retried {} delta.iso\n", short(4)),
        "{}",
        retried.err
    );
    let listed = server.bitwire(&["ls", "--state", "paused"]).await;
    assert!(listed.out.contains("alpha.iso"), "{}", listed.out);
    assert!(!listed.out.contains("beta.iso"), "{}", listed.out);
}

#[tokio::test]
async fn rm_removes_finished_and_unfinished_jobs_from_the_real_engine() {
    let server = engine().await;

    let finished = server.bitwire(&["rm", &short(3), "--yes"]).await;
    let refused = server.bitwire(&["rm", &short(1), "--yes"]).await;
    let cancelled = server.bitwire(&["rm", &short(1), "--cancel", "--yes"]).await;

    assert_eq!(
        finished.out,
        format!("Removed {} gamma.iso\n", short(3)),
        "{}",
        finished.err
    );
    assert_eq!(refused.code, 2, "{}", refused.err);
    assert_eq!(
        cancelled.out,
        format!("Removed {} alpha.iso\n", short(1)),
        "{}",
        cancelled.err
    );
    let listed = server.bitwire(&["ls", "--all"]).await;
    assert!(!listed.out.contains("gamma.iso"), "{}", listed.out);
    assert!(!listed.out.contains("alpha.iso"), "{}", listed.out);
    assert!(listed.out.contains("beta.iso"), "{}", listed.out);
}

#[tokio::test]
async fn mv_moves_a_job_to_another_queue_of_the_real_engine() {
    let server = engine().await;

    let moved = server.bitwire(&["mv", &short(1), "--queue", "default"]).await;

    assert_eq!(
        moved.out,
        format!("Moved {} alpha.iso\n", short(1)),
        "{}",
        moved.err
    );
    let listed = server.bitwire(&["ls", "--queue", "default"]).await;
    assert!(listed.out.contains("alpha.iso"), "{}", listed.out);
}

#[tokio::test]
async fn limit_sets_shows_and_clears_the_real_engines_limits() {
    let server = engine().await;

    let set = server.bitwire(&["limit", "5M"]).await;
    let queue = server.bitwire(&["limit", "512Ki", "--queue", "night"]).await;
    let shown = server.bitwire(&["limit"]).await;
    let off = server.bitwire(&["limit", "off"]).await;
    let refused = server.bitwire(&["limit", "10B"]).await;

    assert_eq!(set.out, "Limit set to 4.8 MiB/s\n", "{}", set.err);
    assert_eq!(
        queue.out, "Limit of queue Night set to 512.0 KiB/s\n",
        "{}",
        queue.err
    );
    assert!(shown.out.contains("all downloads  4.8 MiB/s"), "{}", shown.out);
    assert!(shown.out.contains("queue Night    512.0 KiB/s"), "{}", shown.out);
    assert_eq!(off.out, "Limit removed\n", "{}", off.err);
    assert_eq!(refused.code, 2, "{}", refused.err);
    assert!(refused.err.starts_with("error: "), "{}", refused.err);
}

#[tokio::test]
async fn queue_makes_changes_holds_moves_and_deletes_a_queue_of_the_real_engine() {
    let server = engine().await;

    let made = server
        .bitwire(&["queue", "create", "Evening", "--at-once", "2"])
        .await;
    let renamed = server
        .bitwire(&["queue", "set", "evening", "--name", "Nightfall", "--at-once", "4"])
        .await;
    let listed = server.bitwire(&["queue", "ls"]).await;
    let held = server.bitwire(&["queue", "pause", "nightfall"]).await;
    let moved = server.bitwire(&["queue", "move", "nightfall", "--first"]).await;
    let kept = server.bitwire(&["queue", "rm", "Default", "--yes"]).await;
    let removed = server.bitwire(&["queue", "rm", "nightfall", "--yes"]).await;

    assert_eq!(made.out, "Created Evening\n", "{}", made.err);
    assert_eq!(
        renamed.out, "Renamed Evening to Nightfall\nSet Nightfall to 4 at once\n",
        "{}",
        renamed.err
    );
    assert!(listed.out.contains("Nightfall"), "{}", listed.out);
    assert_eq!(held.out, "Paused Nightfall\n", "{}", held.err);
    assert_eq!(moved.out, "Moved Nightfall\n", "{}", moved.err);
    assert_eq!(kept.code, 2, "{}", kept.err);
    assert_eq!(kept.err, "error: the default queue cannot be removed\n");
    assert_eq!(removed.out, "Deleted Nightfall\n", "{}", removed.err);
}
