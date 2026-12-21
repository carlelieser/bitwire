//! `StatePort` job log: entries read back in order and after a `seq`, stay
//! within their bounds, leave with their job, and come back with their
//! `seq` when put back.

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, LogEntry, LogEvent};
use bw_core::ports::{StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    entries_read_back_in_order(state).await;
    a_job_keeps_only_its_newest_entries(state).await;
    the_store_keeps_only_the_newest_appends(state).await;
    entries_leave_with_their_job_and_come_back_with_their_seq(state).await;
    entries_need_their_job(state).await;
}

fn entry(at: i64, event: LogEvent) -> LogEntry {
    LogEntry {
        at: Timestamp(at),
        event,
    }
}

fn append(job: JobId, at: i64, event: LogEvent) -> StateWrite {
    StateWrite::AppendLog {
        job,
        entry: entry(at, event),
    }
}

fn failed() -> LogEvent {
    LogEvent::Failed {
        error: JobErrorKind::HttpStatus,
        message: Some("HTTP 404".to_owned()),
    }
}

/// A job with an `added` entry and then `count` more, in one batch.
async fn logged(state: &dyn StatePort, n: u64, count: usize) -> JobId {
    let logged = job(n, MAIN, "logged.bin", "https://example.com/logged.bin");
    let id = logged.id;
    let mut writes = vec![StateWrite::put_job(logged), append(id, 0, LogEvent::Added)];
    let at = (1..).take(count);
    writes.extend(at.map(|at| append(id, at, LogEvent::Started)));
    commit(state, writes).await;
    id
}

async fn entries_read_back_in_order(state: &dyn StatePort) {
    let id = logged(state, 41, 0).await;
    commit(
        state,
        vec![append(id, 7, LogEvent::Started), append(id, 8, failed())],
    )
    .await;

    let log = state.job_log(id, None).await.expect("log");
    let events: Vec<_> = log.entries.iter().map(|logged| &logged.entry).collect();
    assert_eq!(
        events,
        [
            &entry(0, LogEvent::Added),
            &entry(7, LogEvent::Started),
            &entry(8, failed())
        ],
        "entries did not read back in order"
    );
    assert!(!log.has_earlier, "a log that starts with added lost nothing");
    let newer = state.job_log(id, Some(log.entries[1].seq)).await.expect("log");
    assert_eq!(newer.entries, log.entries[2..], "after a seq, only newer entries");
    assert!(log.entries.windows(2).all(|pair| pair[0].seq < pair[1].seq));
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
}

async fn a_job_keeps_only_its_newest_entries(state: &dyn StatePort) {
    let per_job = usize::try_from(ENTRIES_PER_JOB).expect("small bound");
    let id = logged(state, 42, per_job - 1).await;
    assert!(!state.job_log(id, None).await.expect("log").has_earlier);

    commit(state, vec![append(id, 9_999, failed())]).await;

    let log = state.job_log(id, None).await.expect("log");
    assert_eq!(log.entries.len(), per_job, "the job kept more than its bound");
    assert_eq!(
        log.entries[0].entry,
        entry(1, LogEvent::Started),
        "not the oldest dropped"
    );
    assert_eq!(log.entries[per_job - 1].entry, entry(9_999, failed()));
    assert!(log.has_earlier, "a log without its start says so");
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
}

async fn the_store_keeps_only_the_newest_appends(state: &dyn StatePort) {
    let first = logged(state, 43, 2).await;
    let per_job = usize::try_from(ENTRIES_PER_JOB).expect("small bound");
    let jobs = ENTRIES_KEPT.div_ceil(ENTRIES_PER_JOB);
    let mut others = Vec::new();
    for n in 0..jobs {
        others.push(logged(state, 400 + n, per_job - 1).await);
    }

    let log = state.job_log(first, None).await.expect("log");
    assert_eq!(
        log.entries,
        Vec::new(),
        "entries older than the newest appends stayed"
    );
    let newest = state.job_log(others[others.len() - 1], None).await.expect("log");
    assert_eq!(newest.entries.len(), per_job, "the newest appends went");
    let deletes = others.into_iter().chain([first]).map(StateWrite::DeleteJob);
    commit(state, deletes.collect()).await;
}

async fn entries_leave_with_their_job_and_come_back_with_their_seq(state: &dyn StatePort) {
    let id = logged(state, 44, 2).await;
    let before = state.job_log(id, None).await.expect("log").entries;
    let record = state.job(id).await.expect("job").expect("stored");

    commit(state, vec![StateWrite::DeleteJob(id)]).await;
    commit(state, vec![StateWrite::put_job(record.clone())]).await;
    let gone = state.job_log(id, None).await.expect("log");
    assert_eq!(gone.entries, Vec::new(), "the log outlived its job");

    let put = StateWrite::PutLog {
        job: id,
        entries: before.clone(),
    };
    commit(state, vec![put]).await;
    assert_eq!(state.job_log(id, None).await.expect("log").entries, before);
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
}

async fn entries_need_their_job(state: &dyn StatePort) {
    let orphan = job(45, MAIN, "orphan.bin", "https://example.com/orphan.bin").id;

    let error = state
        .commit(vec![append(orphan, 1, LogEvent::Added)])
        .await
        .expect_err("an entry for no job");

    assert_eq!(error.kind, StateErrorKind::MissingParent);
}
