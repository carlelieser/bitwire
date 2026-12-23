//! `StatePort` job log: entries read back in order and after a `seq`, stay
//! within their bounds, leave with their job, and come back with their
//! `seq` when put back.

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, LogEntry, LogEvent};
use bw_core::ports::{FailureDetail, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    entries_read_back_in_order(state).await;
    a_job_keeps_only_its_newest_entries(state).await;
    the_store_keeps_only_its_newest_rows(state).await;
    a_log_the_bounds_emptied_says_so(state).await;
    repeated_connection_failures_become_one_entry(state).await;
    entries_leave_with_their_job_and_come_back_with_their_seq(state).await;
    entries_need_their_job(state).await;
    a_job_reads_back_with_its_log(state).await;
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
        error: JobErrorKind::Storage,
        message: Some("the credential store is locked".to_owned()),
        storage: None,
        detail: Some(FailureDetail::CredentialsUnavailable),
        is_truncated: false,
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

async fn entry_count(state: &dyn StatePort, jobs: &[JobId]) -> usize {
    let mut count = 0;
    for job in jobs {
        count += state.job_log(*job, None).await.expect("log").entries.len();
    }
    count
}

/// A job flooding its log keeps only its newest entries and takes none of
/// another job's; the store as a whole keeps its newest rows.
async fn the_store_keeps_only_its_newest_rows(state: &dyn StatePort) {
    let per_job = usize::try_from(ENTRIES_PER_JOB).expect("small bound");
    let kept = usize::try_from(ENTRIES_KEPT).expect("small bound");
    let first = logged(state, 43, 2).await;
    let flooding = logged(state, 44, kept).await;
    let quiet = state.job_log(first, None).await.expect("log");
    assert_eq!(quiet.entries.len(), 3, "a flooding job took another's entries");

    let mut jobs = vec![first, flooding];
    for n in 0..(kept / per_job - 1) {
        jobs.push(logged(state, 400 + u64::try_from(n).expect("few"), per_job - 1).await);
    }

    assert_eq!(
        entry_count(state, &jobs).await,
        kept,
        "the store kept more than its bound"
    );
    let oldest = state.job_log(first, None).await.expect("log");
    assert_eq!(oldest.entries, Vec::new(), "not the oldest rows dropped");
    commit(state, vec![StateWrite::DeleteJob(flooding)]).await;
    jobs.retain(|job| *job != flooding);
    jobs.push(logged(state, 499, per_job - 1).await);
    let next_oldest = state.job_log(jobs[1], None).await.expect("log");
    assert_eq!(
        next_oldest.entries.len(),
        per_job,
        "rows a removed job left counted"
    );
    commit(state, jobs.into_iter().map(StateWrite::DeleteJob).collect()).await;
}

/// Entries put back while the store is full are the oldest, so they go;
/// a log the bounds emptied says entries were removed.
async fn a_log_the_bounds_emptied_says_so(state: &dyn StatePort) {
    let per_job = usize::try_from(ENTRIES_PER_JOB).expect("small bound");
    let kept = usize::try_from(ENTRIES_KEPT).expect("small bound");
    let id = logged(state, 46, 2).await;
    let record = state.job(id).await.expect("job").expect("stored");
    let entries = state.job_log(id, None).await.expect("log").entries;
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
    let mut jobs = Vec::new();
    for n in 0..(kept / per_job) {
        jobs.push(logged(state, 500 + u64::try_from(n).expect("few"), per_job - 1).await);
    }

    let put = StateWrite::PutLog { job: id, entries };
    commit(state, vec![StateWrite::put_job(record), put]).await;

    let log = state.job_log(id, None).await.expect("log");
    assert_eq!(log.entries, Vec::new(), "entries older than the bound came back");
    assert!(log.has_earlier, "an emptied log did not say entries were removed");
    jobs.push(id);
    commit(state, jobs.into_iter().map(StateWrite::DeleteJob).collect()).await;
}

fn connection_failed(job: JobId, at: i64, error: JobErrorKind) -> StateWrite {
    let message = format!("failed at {at}");
    let entry = LogEntry::connection_failed(Timestamp(at), error, message);
    StateWrite::AppendLog { job, entry }
}

/// A thousand network failures, from 10 to 1,009, as one entry.
fn merged_failures() -> LogEntry {
    LogEntry {
        at: Timestamp(1_009),
        event: LogEvent::ConnectionFailed {
            error: JobErrorKind::Network,
            message: "failed at 1009".to_owned(),
            count: 1_000,
            first_at: 10,
            is_truncated: false,
        },
    }
}

fn refused(at: i64) -> LogEntry {
    LogEntry::connection_failed(Timestamp(at), JobErrorKind::HttpStatus, format!("failed at {at}"))
}

/// Connection failures of one kind in a row become one entry, with their
/// count and first time, that a follower sees as new.
async fn repeated_connection_failures_become_one_entry(state: &dyn StatePort) {
    let id = logged(state, 48, 0).await;
    commit(state, vec![connection_failed(id, 10, JobErrorKind::Network)]).await;
    let seen = state.job_log(id, None).await.expect("log").entries[1].seq;
    let repeats = (11..1_010).map(|at| connection_failed(id, at, JobErrorKind::Network));
    commit(state, repeats.collect()).await;
    let others = vec![
        connection_failed(id, 2_000, JobErrorKind::HttpStatus),
        append(id, 2_001, LogEvent::Started),
        connection_failed(id, 2_002, JobErrorKind::HttpStatus),
    ];
    commit(state, others).await;

    let log = state.job_log(id, None).await.expect("log");
    let events: Vec<_> = log.entries.iter().map(|logged| &logged.entry).collect();
    let merged = merged_failures();
    assert_eq!(
        events,
        [
            &entry(0, LogEvent::Added),
            &merged,
            &refused(2_000),
            &entry(2_001, LogEvent::Started),
            &refused(2_002)
        ],
        "repeated failures were not merged, or others were"
    );
    let newer = state.job_log(id, Some(seen)).await.expect("log");
    assert_eq!(
        newer.entries[0].entry, merged,
        "a follower missed the merged entry"
    );
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
}

async fn entries_leave_with_their_job_and_come_back_with_their_seq(state: &dyn StatePort) {
    let id = logged(state, 47, 2).await;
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

async fn a_job_reads_back_with_its_log(state: &dyn StatePort) {
    let id = logged(state, 49, 2).await;
    let after = Some(state.job_log(id, None).await.expect("log").entries[0].seq);

    let (job, log) = state
        .job_with_log(id, after)
        .await
        .expect("read")
        .expect("the job");

    assert_eq!(
        Some(job),
        state.job(id).await.expect("job"),
        "another job came back"
    );
    assert_eq!(
        log,
        state.job_log(id, after).await.expect("log"),
        "another log came back"
    );
    commit(state, vec![StateWrite::DeleteJob(id)]).await;
    let gone = state.job_with_log(id, None).await.expect("read");
    assert_eq!(gone, None, "a removed job came back");
}
