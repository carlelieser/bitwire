//! `StatePort::find_jobs` reads text by `bw_core::search`: decomposed
//! accents, Turkish i, Greek final sigma, case pairs Unicode added late,
//! compatibility symbols, scripts with marks, decoded URLs and paths, and
//! substrings of scripts written without spaces.

use bw_core::ids::QueueId;
use bw_core::locator::Locator;
use bw_core::ports::{JobMatch, JobOrder, JobQuery, JobRecord, StatePort, StateWrite};
use bw_core::search::SearchText;

use super::state::{commit, job, queue};

const SEARCHED: QueueId = QueueId::from_parts(7, 1);

/// Names and inputs of the jobs searched, by id; `None` is a local file.
const JOBS: [(&str, Option<&str>); 12] = [
    ("re\u{301}sume\u{301} final.pdf", Some("https://example.com/r")),
    ("İstanbul.jpg", Some("https://example.com/i")),
    ("ΟΔΗΓΟΣ.pdf", Some("https://example.com/o")),
    ("ᏣᎳᎩ.txt", Some("https://example.com/c")),
    ("ᲡᲐᲥᲐᲠᲗᲕᲔᲚᲝ.txt", Some("https://example.com/g")),
    ("Ⓐrchive.zip", Some("https://example.com/a")),
    ("नमस्ते दुनिया.mp3", Some("https://example.com/d")),
    ("canción.mp3", None),
    ("menu.pdf", Some("https://example.com/Caf%C3%A9/m")),
    ("k.bin", Some("https://xn--bcher-kva.example/k")),
    ("東京タワー動画.mp4", Some("https://example.com/t")),
    ("ไม่มีปัญหา.txt", Some("https://example.com/h")),
];

/// Runs the suite; no other suite uses its queue.
pub async fn run(state: &dyn StatePort) {
    let jobs = seed(state).await;
    let cases: Vec<(String, &[usize])> = vec![
        ("résumé".into(), &[0]),
        ("RESU".into(), &[0]),
        ("re\u{301}su".into(), &[0]),
        ("istanbul".into(), &[1]),
        ("ISTANBUL".into(), &[1]),
        ("ıstan".into(), &[1]),
        ("οδηγός".into(), &[2]),
        ("Οδηγοσ".into(), &[2]),
        (lower_case("ᏣᎳᎩ"), &[3]),
        ("ᏣᎳ".into(), &[3]),
        ("საქართველო".into(), &[4]),
        ("archive".into(), &[5]),
        ("Ⓐr".into(), &[5]),
        ("नमस्ते".into(), &[6]),
        ("दुनि".into(), &[6]),
        ("ते".into(), &[]),
        ("musica".into(), &[7]),
        ("Música cancion".into(), &[7]),
        ("café".into(), &[8]),
        ("cafe menu".into(), &[8]),
        ("bücher".into(), &[9]),
        ("BUCHER".into(), &[9]),
        ("動画".into(), &[10]),
        ("タワー".into(), &[10]),
        ("画".into(), &[10]),
        ("東京動画".into(), &[]),
        ("ปัญหา".into(), &[11]),
        ("caf%C3%A9".into(), &[]),
        ("xn".into(), &[]),
    ];
    for (text, expected) in cases {
        let ids: Vec<_> = expected.iter().map(|&pick| jobs[pick].id).collect();
        assert_eq!(found(state, &text).await, ids, "text {text:?}");
    }
    a_renamed_job_is_found_by_its_new_name(state).await;
}

async fn a_renamed_job_is_found_by_its_new_name(state: &dyn StatePort) {
    let mut renamed = job(750, SEARCHED, "before.bin", "https://example.com/x");
    commit(state, vec![StateWrite::put_job(renamed.clone())]).await;
    renamed.name = "after.bin".into();
    commit(state, vec![StateWrite::put_job(renamed.clone())]).await;

    assert_eq!(found(state, "before").await, []);
    assert_eq!(found(state, "after").await, [renamed.id]);
}

fn lower_case(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn searched_jobs() -> Vec<JobRecord> {
    let file = std::env::temp_dir().join("Música").join("canción.mp3");
    (700..)
        .zip(JOBS)
        .map(|(n, (name, url))| {
            let mut searched = job(n, SEARCHED, name, "https://example.com/");
            searched.input = url.map_or_else(
                || Locator::from_path(&file).expect("absolute path"),
                |url| Locator::parse(url).expect("contract URL"),
            );
            searched
        })
        .collect()
}

async fn seed(state: &dyn StatePort) -> Vec<JobRecord> {
    let jobs = searched_jobs();
    let mut writes = vec![StateWrite::PutQueue(queue(SEARCHED, "Search words"))];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    commit(state, writes).await;
    jobs
}

async fn found(state: &dyn StatePort, text: &str) -> Vec<bw_core::ids::JobId> {
    let filter = JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        queue: Some(SEARCHED),
        ..JobMatch::default()
    };
    let query = JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: 100,
    };
    let jobs = state.find_jobs(&query).await.expect("find jobs").jobs;
    jobs.iter().map(|job| job.id).collect()
}
