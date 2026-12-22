//! `duplicates_of` says, before an add, what `add_all` then does with each
//! row under `skip`, `replace`, and `error`, for the cases in
//! `api/duplicate-cases.json`, which the preview fake engine's tests run
//! too, so its rule keeps to the engine's: both settle duplicates with one
//! rule (ARCHITECTURE §9.2).

mod support;

use bw_app::{AddJob, AppError, Data, Duplicate};
use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::{StatePort, StateWrite};
use serde::Deserialize;
use support::{BLOCK, Fixture, GatedProtocol};

const CASES: &str = include_str!("../../../api/duplicate-cases.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Case {
    about: String,
    /// The inputs of the jobs there are, in the order they were added.
    jobs: Vec<String>,
    /// The inputs of jobs stored with a login in their link, as those added
    /// before the login moved out of it are; the engine compares them as
    /// stored.
    #[serde(default)]
    stored_with_login: Vec<String>,
    rows: Vec<String>,
    /// Which rows are checked, as the add dialog has them; all of them when
    /// absent. Only the checked rows are asked about and added, so
    /// `expected` has an entry for each of them.
    checked: Option<Vec<bool>>,
    expected: Vec<Expected>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Expected {
    Fresh,
    /// The job at this place in `jobs`.
    Existing {
        job: usize,
    },
    Repeat {
        of: usize,
    },
}

fn cases() -> Vec<Case> {
    let cases: Vec<Case> = serde_json::from_str(CASES).expect("the file lists cases");
    assert!(!cases.is_empty());
    cases
}

fn download(url: &str) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    }
}

async fn started(case: &Case) -> (Fixture, Vec<JobId>) {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let adds = case.jobs.iter().map(|input| download(input)).collect();
    let added = fixture
        .engine
        .add_all(adds, OnDuplicate::Add)
        .await
        .expect("seed");
    let ids = added.jobs.iter().map(|job| job.id).collect();
    for (place, input) in case.stored_with_login.iter().enumerate() {
        let mut job = fixture
            .engine
            .add(download(&format!("https://example.com/files/stored-{place}.bin")))
            .await
            .expect("seed");
        job.input = Locator::parse(input).expect("URL");
        fixture
            .state
            .commit(vec![StateWrite::put_job(job)])
            .await
            .expect("store with a login");
    }
    (fixture, ids)
}

/// The rows the dialog sends: the checked ones.
fn sent(case: &Case) -> Vec<&String> {
    let is_checked = |place: usize| case.checked.as_ref().is_none_or(|checked| checked[place]);
    let rows = case.rows.iter().enumerate();
    rows.filter(|(place, _)| is_checked(*place))
        .map(|(_, row)| row)
        .collect()
}

fn adds(case: &Case) -> Vec<AddJob> {
    sent(case).into_iter().map(|row| download(row)).collect()
}

fn found_as(found: &[Duplicate], ids: &[JobId]) -> Vec<Expected> {
    let place = |id: JobId| ids.iter().position(|seeded| *seeded == id).expect("a seeded job");
    let each = |duplicate: &Duplicate| match duplicate {
        Duplicate::Fresh => Expected::Fresh,
        Duplicate::Existing(job) => Expected::Existing { job: place(job.id) },
        Duplicate::Repeat(of) => Expected::Repeat { of: *of },
    };
    found.iter().map(each).collect()
}

fn count(case: &Case, is_counted: impl Fn(&Expected) -> bool) -> usize {
    case.expected
        .iter()
        .filter(|expected| is_counted(expected))
        .count()
}

/// The seeded jobs the cases' rows found, in the order of the rows.
fn named(case: &Case, ids: &[JobId]) -> Vec<JobId> {
    let existing = case.expected.iter().filter_map(|expected| match expected {
        Expected::Existing { job } => Some(ids[*job]),
        _ => None,
    });
    existing.collect()
}

/// How many seeded jobs the add replaces: every one that has a link found.
fn replaced(case: &Case) -> usize {
    let found: Vec<&String> = case
        .expected
        .iter()
        .filter_map(|expected| match expected {
            Expected::Existing { job } => Some(&case.jobs[*job]),
            _ => None,
        })
        .collect();
    case.jobs.iter().filter(|input| found.contains(input)).count()
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_the_add_skips_and_adds() {
    for case in cases() {
        let (fixture, ids) = started(&case).await;
        let links = sent(&case)
            .into_iter()
            .map(|row| Locator::parse(row).expect("URL"))
            .collect();
        let found = fixture.engine.duplicates_of(links).await.expect("duplicates");
        assert_eq!(found_as(&found, &ids), case.expected, "{}", case.about);

        let added = fixture
            .engine
            .add_all(adds(&case), OnDuplicate::Skip)
            .await
            .expect("skip");

        let skipped: Vec<JobId> = added.skipped.iter().map(|job| job.id).collect();
        assert_eq!(skipped, named(&case, &ids), "{}: skipped", case.about);
        let is_fresh = |expected: &Expected| *expected == Expected::Fresh;
        assert_eq!(added.jobs.len(), count(&case, is_fresh), "{}: added", case.about);
    }
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_error_refuses() {
    for case in cases() {
        let (fixture, ids) = started(&case).await;

        let refused = fixture.engine.add_all(adds(&case), OnDuplicate::Error).await;

        match named(&case, &ids).first() {
            Some(job) => assert_eq!(refused.err(), Some(AppError::Duplicate(*job)), "{}", case.about),
            None => assert!(refused.is_ok(), "{}: nothing to refuse", case.about),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_replace_removes() {
    for case in cases() {
        let (fixture, ids) = started(&case).await;

        fixture
            .engine
            .add_all(adds(&case), OnDuplicate::Replace)
            .await
            .expect("replace");

        let left = fixture.engine.jobs().await.expect("jobs");
        let is_kept = |expected: &Expected| !matches!(expected, Expected::Repeat { .. });
        let old = ids.len() + case.stored_with_login.len() - replaced(&case);
        assert_eq!(
            left.len(),
            old + count(&case, is_kept),
            "{}: after replace",
            case.about
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_repeat_rows_login_is_dropped_and_reported() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let rows = [
        "https://example.com/files/b.bin",
        "https://user:secret@example.com/files/b.bin",
    ];
    let adds = rows.iter().map(|row| download(row)).collect();

    let added = fixture
        .engine
        .add_all(adds, OnDuplicate::Skip)
        .await
        .expect("add");

    assert_eq!(added.jobs.len(), 1);
    assert_eq!(
        added.unapplied_contexts,
        [1],
        "the second row's login went with the row"
    );
}

const SAME: &str = "https://example.com/files/same.bin";

#[tokio::test(start_paused = true)]
async fn a_job_added_after_the_check_is_still_caught_by_the_add() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let link = Locator::parse(SAME).expect("URL");
    let found = fixture
        .engine
        .duplicates_of(vec![link])
        .await
        .expect("duplicates");
    assert_eq!(found, [Duplicate::Fresh]);

    let seeded = fixture
        .engine
        .add(download(SAME))
        .await
        .expect("another window adds it");
    let added = fixture
        .engine
        .add_all(vec![download(SAME)], OnDuplicate::Skip)
        .await
        .expect("skip");

    assert!(
        added.jobs.is_empty(),
        "the add did not add what the check called fresh"
    );
    assert_eq!(
        added.skipped.iter().map(|job| job.id).collect::<Vec<_>>(),
        [seeded.id]
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_removed_after_the_check_leaves_replace_a_plain_add() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let seeded = fixture.engine.add(download(SAME)).await.expect("seed");
    let link = Locator::parse(SAME).expect("URL");
    let found = fixture
        .engine
        .duplicates_of(vec![link])
        .await
        .expect("duplicates");
    assert!(matches!(found.as_slice(), [Duplicate::Existing(job)] if job.id == seeded.id));

    fixture
        .engine
        .remove(seeded.id, Data::Keep)
        .await
        .expect("another window removes it");
    let added = fixture
        .engine
        .add_all(vec![download(SAME)], OnDuplicate::Replace)
        .await
        .expect("replace");

    assert_eq!(added.jobs.len(), 1, "nothing was left to replace");
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 1);
}
