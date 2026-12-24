//! `StatePort::find_jobs`: pages by id with checksums, search words start
//! words of the name or URL in any case and accent, query syntax is read
//! as words, and each filter keeps only its jobs, which `count_jobs`
//! counts.

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::id_prefix::IdPrefix;
use bw_core::ids::QueueId;
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State};
use bw_core::ports::{
    JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SizeRange, StatePort, StateWrite, TimeRange,
};
use bw_core::search::SearchText;

use super::state::{commit, job, queue};

const SEARCHED: QueueId = QueueId::from_parts(6, 1);
const ASIDE: QueueId = QueueId::from_parts(6, 2);

/// Runs the suite; no other suite uses its queues.
pub async fn run(state: &dyn StatePort) {
    let jobs = seed(state).await;
    pages_by_id_with_checksums(state, &jobs).await;
    words_start_words_in_any_case_and_accent(state, &jobs).await;
    query_syntax_is_read_as_words(state, &jobs).await;
    filters_keep_only_their_jobs(state, &jobs).await;
    an_id_prefix_keeps_the_jobs_that_start_with_it(state, &jobs).await;
    a_prefix_length_tells_a_job_apart_from_every_other(state, &jobs).await;
}

/// The four jobs searched, by id: complete, failed, paused, and one aside.
fn searched_jobs() -> Vec<JobRecord> {
    let mut complete = job(
        600,
        SEARCHED,
        "Ubuntu Desktop.iso",
        "https://releases.ubuntu.com/24.04/d.iso",
    );
    complete.state = State::Complete;
    complete.total_bytes = Some(5_000);
    complete.position = 9;
    complete.category = "disk_images".to_owned();
    complete.checksums = vec![Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256")];
    let mut failed = job(
        601,
        SEARCHED,
        "Café Ελληνικά ПРИВЕТ.mkv",
        "https://cdn.example.org/v/1",
    );
    failed.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    failed.total_bytes = None;
    failed.category = "video".to_owned();
    let mut paused = job(
        602,
        SEARCHED,
        "Tiếng Việt notes.txt",
        "https://files.example.net/n",
    );
    paused.state = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    paused.total_bytes = Some(10_000);
    let mut aside = job(603, ASIDE, "ubuntu server.iso", "https://cdimage.example.org/s");
    aside.total_bytes = Some(5_000);
    aside.category = "disk_images".to_owned();
    vec![complete, failed, paused, aside]
}

async fn seed(state: &dyn StatePort) -> Vec<JobRecord> {
    let jobs = searched_jobs();
    let mut writes = vec![
        StateWrite::PutQueue(queue(SEARCHED, "Searched")),
        StateWrite::PutQueue(queue(ASIDE, "Aside")),
    ];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    writes.push(StateWrite::PutChecksums {
        job: jobs[0].id,
        checksums: jobs[0].checksums.clone(),
    });
    commit(state, writes).await;
    jobs
}

async fn found(state: &dyn StatePort, filter: JobMatch) -> Vec<JobRecord> {
    let query = JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: 100,
    };
    state.find_jobs(&query).await.expect("find jobs").jobs
}

fn searched(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        queue: Some(SEARCHED),
        ..JobMatch::default()
    }
}

fn picked(jobs: &[JobRecord], picks: &[usize]) -> Vec<JobRecord> {
    picks.iter().map(|&pick| jobs[pick].clone()).collect()
}

async fn pages_by_id_with_checksums(state: &dyn StatePort, jobs: &[JobRecord]) {
    let in_queue = JobMatch {
        queue: Some(SEARCHED),
        ..JobMatch::default()
    };
    let mut query = JobQuery {
        filter: in_queue,
        order: JobOrder::default(),
        after: None,
        limit: 2,
    };
    let first = state.find_jobs(&query).await.expect("first page").jobs;
    query.after = Some(JobCursor::after(&jobs[1], JobOrder::default()));
    let second = state.find_jobs(&query).await.expect("second page").jobs;

    assert_eq!(first, picked(jobs, &[0, 1]), "by id, whatever the position");
    assert_eq!(second, picked(jobs, &[2]));
}

async fn words_start_words_in_any_case_and_accent(state: &dyn StatePort, jobs: &[JobRecord]) {
    let cases: [(&str, &[usize]); 12] = [
        ("ubun", &[0]),
        ("UBUNTU releases", &[0]),
        ("24 desk", &[0]),
        ("cafe", &[1]),
        ("CAFÉ", &[1]),
        ("ελλην", &[1]),
        ("привет", &[1]),
        ("TIENG viet", &[2]),
        ("ubuntu fedora", &[]),
        ("buntu", &[]),
        ("", &[]),
        (" -- . ", &[]),
    ];
    for (text, expected) in cases {
        assert_found(state, searched(text), &picked(jobs, expected)).await;
    }
}

async fn query_syntax_is_read_as_words(state: &dyn StatePort, jobs: &[JobRecord]) {
    let cases: [(&str, &[usize]); 9] = [
        ("ubuntu OR fedora", &[]),
        ("name:ubuntu", &[]),
        ("NEAR(ubuntu desktop)", &[]),
        ("\"ubuntu", &[0]),
        ("ubu*", &[0]),
        ("^ubuntu -desk +24", &[0]),
        ("ubuntu') OR 1=1 --", &[]),
        ("'; DROP TABLE jobs; --", &[]),
        ("\"\"\"", &[]),
    ];
    for (text, expected) in cases {
        assert_eq!(
            found(state, searched(text)).await,
            picked(jobs, expected),
            "text {text:?}"
        );
    }
    assert_eq!(found(state, searched("ubuntu")).await, picked(jobs, &[0]));
}

async fn filters_keep_only_their_jobs(state: &dyn StatePort, jobs: &[JobRecord]) {
    let at = |pick: usize| Some(jobs[pick].created_at);
    let size = |min, max| SizeRange { min, max };
    let cases: [(JobMatch, &[usize]); 10] = [
        (states(&[JobState::Complete]), &[0]),
        (states(&[JobState::Failed, JobState::Paused]), &[1, 2]),
        (
            in_range(TimeRange {
                since: at(1),
                before: None,
            }),
            &[1, 2],
        ),
        (
            in_range(TimeRange {
                since: None,
                before: at(2),
            }),
            &[0, 1],
        ),
        (sized(size(Some(5_000), None)), &[0, 2]),
        (sized(size(None, Some(5_000))), &[0]),
        (sized(size(Some(5_001), Some(10_000))), &[2]),
        (categorized("disk_images"), &[0]),
        (aside(None, &[]), &[3]),
        (aside(Some("UBUNTU"), &[JobState::Queued]), &[3]),
    ];
    for (filter, expected) in cases {
        assert_found(state, filter, &picked(jobs, expected)).await;
    }
    assert!(
        found(state, aside(Some("ubuntu"), &[JobState::Complete]))
            .await
            .is_empty()
    );
}

async fn an_id_prefix_keeps_the_jobs_that_start_with_it(state: &dyn StatePort, jobs: &[JobRecord]) {
    let texts: Vec<String> = jobs.iter().map(|job| job.id.to_string()).collect();
    let prefixed = |text: &str, states: &[JobState]| JobMatch {
        id_prefix: Some(IdPrefix::parse(text).expect("an id prefix")),
        states: states.to_vec(),
        queue: Some(SEARCHED),
        ..JobMatch::default()
    };
    let cases: [(JobMatch, &[usize]); 5] = [
        (prefixed(&texts[0][..4], &[]), &[0, 1, 2]),
        (prefixed(&texts[1], &[]), &[1]),
        (prefixed(&texts[1][..10].to_lowercase(), &[]), &[1]),
        (prefixed(&texts[1], &[JobState::Complete]), &[]),
        (prefixed("7ZZZ", &[]), &[]),
    ];
    for (filter, expected) in cases {
        assert_found(state, filter, &picked(jobs, expected)).await;
    }
}

/// Each length leaves exactly the job at its prefix among all the stored
/// jobs, and one character less leaves more.
async fn a_prefix_length_tells_a_job_apart_from_every_other(state: &dyn StatePort, jobs: &[JobRecord]) {
    let stored: Vec<String> = state
        .jobs(None)
        .await
        .expect("jobs")
        .iter()
        .map(|job| job.id.to_string())
        .collect();
    let ids: Vec<_> = jobs.iter().map(|job| job.id).collect();
    let lengths = state.id_prefix_lengths(&ids).await.expect("prefix lengths");
    assert_eq!(lengths.len(), ids.len());
    for (id, length) in ids.iter().zip(lengths) {
        let text = id.to_string();
        let sharing = |length: usize| {
            stored
                .iter()
                .filter(|other| other.starts_with(&text[..length]))
                .count()
        };
        assert_eq!(sharing(length), 1, "{text} at {length}");
        assert!(length == 1 || sharing(length - 1) > 1, "{text} at {length}");
    }
}

/// `filter` finds `expected` and counts as many.
async fn assert_found(state: &dyn StatePort, filter: JobMatch, expected: &[JobRecord]) {
    let message = format!("{filter:?}");
    let total = state.count_jobs(&filter).await.expect("count jobs");
    assert_eq!(found(state, filter).await, expected, "{message}");
    let count = u64::try_from(expected.len()).expect("small");
    assert_eq!(total, count, "total of {message}");
}

fn states(states: &[JobState]) -> JobMatch {
    JobMatch {
        states: states.to_vec(),
        queue: Some(SEARCHED),
        ..JobMatch::default()
    }
}

fn in_range(added: TimeRange) -> JobMatch {
    JobMatch {
        added,
        queue: Some(SEARCHED),
        ..JobMatch::default()
    }
}

fn sized(size: SizeRange) -> JobMatch {
    JobMatch {
        size,
        queue: Some(SEARCHED),
        ..JobMatch::default()
    }
}

fn categorized(category: &str) -> JobMatch {
    JobMatch {
        category: Some(category.to_owned()),
        queue: Some(SEARCHED),
        ..JobMatch::default()
    }
}

fn aside(text: Option<&str>, states: &[JobState]) -> JobMatch {
    JobMatch {
        text: text.map(|text| SearchText::parse(text).expect("query within limits")),
        states: states.to_vec(),
        queue: Some(ASIDE),
        ..JobMatch::default()
    }
}
