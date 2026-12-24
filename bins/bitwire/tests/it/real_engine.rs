//! `ls` and `show` against the real engine, on jobs it was given with fixed
//! ids, so a parameter the engine does not take, or a limit it refuses,
//! fails here and not only against a fake.

use crate::support::{Running, Setup};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StateWrite};
use serde_json::Value;

const NIGHT: QueueId = QueueId::from_parts(7, 1);

/// Ids whose first characters differ, as ids minted days apart do.
fn id(n: u64) -> JobId {
    JobId::from_parts(n << 40, u128::from(n))
}

fn job(n: u64, name: &str, state: State) -> JobRecord {
    JobRecord {
        name: name.to_owned(),
        state,
        total_bytes: Some(2048),
        completed_bytes: 1024,
        category: bw_core::category::OTHER.to_owned(),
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
