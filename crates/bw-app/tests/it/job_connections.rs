//! A job's own connection limit: it replaces `connections.per_job` for
//! that job from its next attempt, the per-host cap still bounds it, and
//! a count outside 1 to 32 is refused before anything changes.

use crate::support;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, idle};
use bw_app::{AddJob, AppError, JobChange, NewJob, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request_rules::RequestField;

/// Four single-block ranges for a job, at most `per_job` and `per_host` at once.
fn setup(per_job: usize, per_host: usize) -> Setup {
    Setup {
        settings: Settings {
            connections_per_job: per_job,
            connections_per_host: per_host,
            min_segment: BLOCK,
            ..support::settings()
        },
        ..Setup::default()
    }
}

fn limited(max_connections: Option<u16>) -> NewJob {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        max_connections,
        ..job.into()
    }
}

/// How many connections the held job opens before anything else happens.
async fn opened(fixture: &Fixture, id: JobId) -> usize {
    fixture.wait_for_state(id, State::Active).await;
    fixture
        .until("a connection", || fixture.protocol.live(URL) > 0)
        .await;
    idle().await;
    fixture.protocol.live(URL)
}

#[tokio::test(start_paused = true)]
async fn a_job_opens_no_more_connections_than_its_own_limit() {
    let fixture = Fixture::start_with(setup(4, 16), GatedProtocol::held()).await;

    let id = fixture.engine.add(limited(Some(2))).await.expect("add").id;

    assert_eq!(opened(&fixture, id).await, 2);
    assert_eq!(
        fixture.engine.job(id).await.expect("job").max_connections,
        Some(2)
    );
}

#[tokio::test(start_paused = true)]
async fn the_host_cap_still_bounds_a_higher_limit() {
    let fixture = Fixture::start_with(setup(1, 3), GatedProtocol::held()).await;

    let id = fixture.engine.add(limited(Some(32))).await.expect("add").id;

    assert_eq!(opened(&fixture, id).await, 3);
}

#[tokio::test(start_paused = true)]
async fn a_changed_limit_applies_from_the_next_attempt() {
    let fixture = Fixture::start_with(setup(4, 16), GatedProtocol::held()).await;
    let id = fixture.engine.add(limited(None)).await.expect("add").id;
    assert_eq!(opened(&fixture, id).await, 4);

    let change = JobChange {
        max_connections: Some(Some(1)),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.expect("update");
    idle().await;
    assert_eq!(
        fixture.protocol.live(URL),
        4,
        "the running attempt keeps its count"
    );
    fixture.engine.pause(id).await.expect("pause");
    fixture
        .until("the attempt closed", || fixture.protocol.live(URL) == 0)
        .await;
    fixture.engine.resume(id).await.expect("resume");

    assert_eq!(opened(&fixture, id).await, 1);
    let cleared = JobChange {
        max_connections: Some(None),
        ..JobChange::default()
    };
    let job = fixture.engine.update_job(id, cleared).await.expect("update");
    assert_eq!(job.max_connections, None, "back to connections.per_job");
}

#[tokio::test(start_paused = true)]
async fn a_count_outside_one_to_thirty_two_is_refused() {
    let fixture = Fixture::start_with(setup(4, 16), GatedProtocol::held()).await;

    for count in [0, 33] {
        let refused = fixture.engine.add(limited(Some(count))).await;
        let Err(AppError::RequestOption(refusal)) = refused else {
            panic!("added with {count}: {refused:?}");
        };
        assert_eq!(refusal.field, RequestField::MaxConnections);
    }
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());

    let id = fixture.engine.add(limited(Some(3))).await.expect("add").id;
    let change = JobChange {
        max_connections: Some(Some(0)),
        ..JobChange::default()
    };
    let refused = fixture.engine.update_job(id, change).await;
    assert!(matches!(refused, Err(AppError::RequestOption(_))), "{refused:?}");
    assert_eq!(
        fixture.engine.job(id).await.expect("job").max_connections,
        Some(3)
    );
}
