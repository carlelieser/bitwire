//! History search and filters over 100,000 and 1,000,000 jobs on an
//! on-disk database (FEATURES F-3.4: under 100 ms over 100k rows). Each
//! lookup reads one `job.list` page of 101 jobs.

use bw_core::job::JobState;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, SizeRange, SortBy, StatePort, TimeRange,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;
use support::{FIRST_ADDED, MAIN, RARE, fill, job};
use tokio::runtime::Runtime;

mod support;

const PAGE: usize = 101;

fn text(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    }
}

/// Complete jobs of at least 500 MB added in the newer half.
fn filtered(jobs: u64) -> JobMatch {
    let half_way = FIRST_ADDED + i64::try_from(jobs / 2).expect("small") * 60;
    JobMatch {
        states: vec![JobState::Complete],
        added: TimeRange {
            since: Some(Timestamp(half_way)),
            before: None,
        },
        size: SizeRange {
            min: Some(500_000_000),
            max: None,
        },
        ..JobMatch::default()
    }
}

/// The word every job has, queued, added in the newest hundredth.
fn every_word_narrowed(jobs: u64) -> JobMatch {
    let newest = FIRST_ADDED + i64::try_from(jobs - jobs / 100).expect("small") * 60;
    JobMatch {
        states: vec![JobState::Queued],
        added: TimeRange {
            since: Some(Timestamp(newest)),
            before: None,
        },
        ..text("example")
    }
}

/// The newest 2,500 jobs, which lie at the far end of the id order.
fn newest_2500(jobs: u64) -> JobMatch {
    let since = FIRST_ADDED + i64::try_from(jobs - 2_500).expect("small") * 60;
    JobMatch {
        added: TimeRange {
            since: Some(Timestamp(since)),
            before: None,
        },
        ..JobMatch::default()
    }
}

fn first_page(filter: JobMatch) -> JobQuery {
    JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: PAGE,
    }
}

fn sorted(filter: JobMatch, by: SortBy, direction: Direction) -> JobQuery {
    JobQuery {
        order: JobOrder { by, direction },
        ..first_page(filter)
    }
}

/// The page that starts nine tenths of the way through the jobs.
fn deep(query: JobQuery, jobs: u64) -> JobQuery {
    let n = jobs - jobs / 10;
    JobQuery {
        after: Some(JobCursor::after(&job(n, jobs), query.order)),
        ..query
    }
}

fn sorts() -> Vec<(&'static str, SortBy, Direction)> {
    vec![
        ("added_newest", SortBy::Added, Direction::Descending),
        ("name", SortBy::Name, Direction::Ascending),
        ("size_largest", SortBy::Size, Direction::Descending),
        ("state", SortBy::State, Direction::Ascending),
        ("checksum", SortBy::Checksum, Direction::Ascending),
    ]
}

fn lookups(jobs: u64) -> Vec<(&'static str, JobQuery)> {
    let rare = JobMatch {
        queue: Some(RARE),
        ..JobMatch::default()
    };
    let word_and_state = JobMatch {
        states: vec![JobState::Queued],
        ..text("photos")
    };
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    vec![
        ("all", first_page(JobMatch::default())),
        ("word", first_page(text("ubuntu"))),
        ("two_words", first_page(text("mirror ubun"))),
        ("one_letter", first_page(text("u"))),
        ("one_job", first_page(text(&(jobs / 2).to_string()))),
        ("no_match", first_page(text("zzz"))),
        ("every_word", first_page(text("example"))),
        ("every_word_narrowed", first_page(every_word_narrowed(jobs))),
        ("filters", first_page(filtered(jobs))),
        ("rare_queue", first_page(rare)),
        ("rare_state_at_end", first_page(paused)),
        ("newest_2500_by_id", first_page(newest_2500(jobs))),
        ("word_and_state", first_page(word_and_state)),
        ("deep_cursor", deep(first_page(JobMatch::default()), jobs)),
        ("every_word_deep_cursor", deep(first_page(text("example")), jobs)),
    ]
}

fn sorted_lookups(jobs: u64) -> Vec<(String, JobQuery)> {
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    let mut lookups = Vec::new();
    for (name, by, direction) in sorts() {
        let all = sorted(JobMatch::default(), by, direction);
        lookups.push((format!("sort_{name}"), all.clone()));
        lookups.push((format!("sort_{name}_deep_cursor"), deep(all, jobs)));
        lookups.push((
            format!("sort_{name}_every_word"),
            sorted(text("example"), by, direction),
        ));
        lookups.push((format!("sort_{name}_word"), sorted(text("ubuntu"), by, direction)));
        lookups.push((
            format!("sort_{name}_rare_state"),
            sorted(paused.clone(), by, direction),
        ));
    }
    lookups.extend(common_filter_lookups());
    lookups
}

/// Filters that keep most jobs, in each sort: complete (three in four),
/// the main queue and the `other` category (all but one in a thousand),
/// and two states.
fn common_filter_lookups() -> Vec<(String, JobQuery)> {
    let complete = JobMatch {
        states: vec![JobState::Complete],
        ..JobMatch::default()
    };
    let main = JobMatch {
        queue: Some(MAIN),
        ..JobMatch::default()
    };
    let other = JobMatch {
        category: Some(bw_core::category::OTHER.to_owned()),
        ..JobMatch::default()
    };
    let two_states = JobMatch {
        states: vec![JobState::Complete, JobState::Queued],
        ..JobMatch::default()
    };
    let mut lookups = vec![(
        "two_states_sort_added_newest".to_owned(),
        sorted(two_states, SortBy::Added, Direction::Descending),
    )];
    for (name, by, direction) in sorts() {
        lookups.push((
            format!("complete_sort_{name}"),
            sorted(complete.clone(), by, direction),
        ));
        lookups.push((
            format!("main_queue_sort_{name}"),
            sorted(main.clone(), by, direction),
        ));
        lookups.push((
            format!("other_category_sort_{name}"),
            sorted(other.clone(), by, direction),
        ));
    }
    lookups
}

/// A page of jobs spread through the history, beside a word every job
/// has, as a client re-checks the jobs it holds.
fn named_every_word(jobs: u64) -> JobMatch {
    let page = u64::try_from(PAGE).expect("small");
    JobMatch {
        ids: (0..page).map(|k| job(k * (jobs / page), jobs).id).collect(),
        ..text("example")
    }
}

/// Ids alone.
fn id_lookups(jobs: u64) -> Vec<(&'static str, JobQuery)> {
    let named = named_every_word(jobs);
    let by_name = |filter| sorted(filter, SortBy::Name, Direction::Ascending);
    vec![
        ("all", first_page(JobMatch::default())),
        ("deep_cursor", deep(first_page(JobMatch::default()), jobs)),
        ("every_word", first_page(text("example"))),
        ("sort_name", by_name(JobMatch::default())),
        ("sort_name_deep_cursor", deep(by_name(JobMatch::default()), jobs)),
        ("sort_name_every_word", by_name(text("example"))),
        (
            "sort_state",
            sorted(JobMatch::default(), SortBy::State, Direction::Ascending),
        ),
        ("named_every_word", by_name(named)),
    ]
}

fn counts(jobs: u64) -> Vec<(&'static str, JobMatch)> {
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    vec![
        ("all", JobMatch::default()),
        ("every_word", text("example")),
        ("word", text("ubuntu")),
        ("every_word_narrowed", every_word_narrowed(jobs)),
        ("filters", filtered(jobs)),
        ("rare_state", paused),
        ("named_every_word", named_every_word(jobs)),
    ]
}

/// The sidebar's counts in one read, and the jobs of one link and of 500
/// links spread over the history, as the add dialog's duplicate check asks.
fn measure_sidebar(runtime: &Runtime, store: &SqliteStore, jobs: u64, iterations: u32) {
    let size = jobs / 1_000;
    bench::per_iteration(&format!("store/job_counts_{size}k"), iterations, || {
        runtime.block_on(store.job_counts()).expect("counts");
    });
    for rows in [1, 500] {
        let inputs: Vec<_> = (0..rows)
            .map(|row| job(row * (jobs / rows), jobs).input)
            .collect();
        bench::per_iteration(
            &format!("store/jobs_with_inputs_{rows}_{size}k"),
            iterations,
            || {
                runtime
                    .block_on(store.jobs_with_inputs(&inputs))
                    .expect("jobs with inputs");
            },
        );
    }
}

fn measure(runtime: &Runtime, jobs: u64, iterations: u32) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bench.db")).expect("open");
    fill(&store, runtime, jobs, |job| job);
    let size = jobs / 1_000;
    let named = lookups(jobs)
        .into_iter()
        .map(|(name, query)| (name.to_owned(), query));
    for (name, query) in named.chain(sorted_lookups(jobs)) {
        bench::per_iteration(&format!("store/find_{name}_{size}k"), iterations, || {
            runtime.block_on(store.find_jobs(&query)).expect("find");
        });
    }
    for (name, query) in id_lookups(jobs) {
        bench::per_iteration(&format!("store/ids_{name}_{size}k"), iterations, || {
            runtime
                .block_on(store.list_job_ids(&query))
                .expect("list job ids");
        });
    }
    for (name, filter) in counts(jobs) {
        bench::per_iteration(&format!("store/count_{name}_{size}k"), iterations, || {
            runtime.block_on(store.count_jobs(&filter)).expect("count");
        });
    }
    measure_sidebar(runtime, &store, jobs, iterations);
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure(&runtime, 100_000, 10);
    measure(&runtime, 1_000_000, 5);
}
