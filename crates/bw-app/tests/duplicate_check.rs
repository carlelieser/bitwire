//! `duplicates_of` says, before an add, what `add_all` then does with each
//! row under `skip`, `replace`, and `error`, for the cases in
//! `api/duplicate-cases.json`, which the preview fake engine's tests run
//! too, so its rule keeps to the engine's: both settle duplicates with one
//! rule (ARCHITECTURE §9.2).

mod support;

use bw_app::{AddJob, AppError, Duplicate};
use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use serde::Deserialize;
use support::{BLOCK, Fixture, GatedProtocol};

const CASES: &str = include_str!("../../../api/duplicate-cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    about: String,
    /// The inputs of the jobs there are, in the order they were added.
    jobs: Vec<String>,
    rows: Vec<String>,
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
    (fixture, ids)
}

fn adds(case: &Case) -> Vec<AddJob> {
    case.rows.iter().map(|row| download(row)).collect()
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

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_the_add_skips_and_adds() {
    for case in cases() {
        let (fixture, ids) = started(&case).await;
        let links = case
            .rows
            .iter()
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
        let named: Vec<JobId> = case
            .expected
            .iter()
            .filter_map(|expected| match expected {
                Expected::Existing { job } => Some(ids[*job]),
                _ => None,
            })
            .collect();
        assert_eq!(skipped, named, "{}: skipped", case.about);
        let is_fresh = |expected: &Expected| *expected == Expected::Fresh;
        assert_eq!(added.jobs.len(), count(&case, is_fresh), "{}: added", case.about);
    }
}

#[tokio::test(start_paused = true)]
async fn the_preview_is_what_error_refuses_and_replace_removes() {
    for case in cases() {
        let (fixture, ids) = started(&case).await;
        let first = case.expected.iter().find_map(|expected| match expected {
            Expected::Existing { job } => Some(ids[*job]),
            _ => None,
        });

        let refused = fixture.engine.add_all(adds(&case), OnDuplicate::Error).await;

        match first {
            Some(job) => assert_eq!(refused.err(), Some(AppError::Duplicate(job)), "{}", case.about),
            None => assert!(refused.is_ok(), "{}: nothing to refuse", case.about),
        }

        let (fixture, ids) = started(&case).await;
        let existing: Vec<&String> = case
            .expected
            .iter()
            .filter_map(|expected| match expected {
                Expected::Existing { job } => Some(&case.jobs[*job]),
                _ => None,
            })
            .collect();
        let replaced = case.jobs.iter().filter(|input| existing.contains(input)).count();
        fixture
            .engine
            .add_all(adds(&case), OnDuplicate::Replace)
            .await
            .expect("replace");

        let left = fixture.engine.jobs().await.expect("jobs");
        let is_kept = |expected: &Expected| !matches!(expected, Expected::Repeat { .. });
        let old = ids.len() - replaced;
        assert_eq!(
            left.len(),
            old + count(&case, is_kept),
            "{}: after replace",
            case.about
        );
    }
}
