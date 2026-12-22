//! A row is sealed bound to the job's link (ARCHITECTURE §5), so its
//! secrets do not hang on the job's log: once the log's bound has dropped
//! the job's `added` entry, they still reach the link.

mod support;

use bw_app::{AddJob, NewJob};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::ENTRIES_PER_JOB;
use bw_testkit::server::{FaultServer, Resource};
use support::stored::{FRESH, Stored, asked, carries_secrets, secrets};

#[tokio::test(flavor = "multi_thread")]
async fn secrets_reach_the_link_after_the_log_drops_the_add() {
    let server = FaultServer::start().await;
    server.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let queue = stored.engine.default_queue();
    stored.engine.pause_queue(queue).await.expect("pause");
    let job = AddJob {
        input: Locator::Url(server.url(FRESH)),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: secrets(),
        ..job.into()
    };
    let id = stored.engine.add(new).await.expect("add").id;
    for _ in 0..ENTRIES_PER_JOB / 2 {
        stored.engine.pause(id).await.expect("pause");
        stored.engine.resume(id).await.expect("resume");
    }
    let (_, log) = stored.engine.job_and_log(id, None).await.expect("log");
    assert!(log.has_earlier, "the add is still logged");

    stored.engine.resume_queue(queue).await.expect("resume");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&server, FRESH);
    assert!(!fetched.is_empty());
    assert!(fetched.iter().all(carries_secrets), "{fetched:?}");
    stored.engine.stop().await;
}
