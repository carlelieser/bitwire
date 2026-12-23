//! The SQLite store and the memory fake find the same jobs for generated
//! names, inputs, and queries.

use crate::support;

use crate::support::Draw;
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{JobMatch, JobOrder, JobQuery, JobRecord, StatePort};
use bw_core::search::SearchText;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;
use unicode_normalization::UnicodeNormalization;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOBS: u64 = 150;
const QUERIES: usize = 400;
const FRAGMENTS: [&str; 44] = [
    "Résumé",
    "re\u{301}sume\u{301}",
    "İstanbul",
    "ıstanbul",
    "ISTANBUL",
    "ΟΔΗΓΟΣ",
    "Οδηγός",
    "ᏣᎳᎩ",
    "ꮳꮃꭹ",
    "ᲡᲐᲥᲐᲠᲗᲕᲔᲚᲝ",
    "საქართველო",
    "Ⓐrchive",
    "ﬁle",
    "Ｆｕｌｌ",
    "ﾃｽﾄ",
    "テスト",
    "नमस्ते",
    "東京タワー",
    "動画",
    "ไม่มี",
    "STRAẞE",
    "straße",
    "łódź",
    "Øre",
    "café",
    "naïve",
    "ǅemal",
    "x²",
    "Ⅷ",
    "😀",
    "-",
    "_",
    ".",
    "2024",
    "a",
    "Ä",
    "ė",
    "Tiếng",
    "🇯🇵",
    "\u{301}",
    "한국어",
    "%41",
    "Ω",
    "ﬀ",
];
const SEPARATORS: [&str; 4] = ["", " ", "-", "."];
const HOSTS: [&str; 4] = ["example.com", "bücher.example", "xn--mnchen-3ya.de", "例え.jp"];

fn text(draw: &mut Draw, parts: usize) -> String {
    let mut text = String::new();
    for _ in 0..parts {
        text.push_str(draw.pick(&FRAGMENTS));
        text.push_str(draw.pick(&SEPARATORS));
    }
    text
}

fn input(draw: &mut Draw) -> Locator {
    let path = text(draw, 2);
    if draw.below(5) == 0 {
        let file = std::env::temp_dir().join(format!("f{path}"));
        return Locator::from_path(&file).expect("absolute path");
    }
    let host = draw.pick(&HOSTS);
    Locator::parse(&format!("https://{host}/{path}?q={}", draw.pick(&FRAGMENTS))).expect("URL")
}

fn generated(n: u64, draw: &mut Draw) -> JobRecord {
    let parts = 1 + draw.below(4);
    let name = text(draw, parts);
    let input = input(draw);
    JobRecord {
        name,
        input,
        ..support::job(JobId::from_parts(n + 1, u128::from(n)), QUEUE)
    }
}

/// A fragment, or the start of one, as typed in another case or form.
fn query(draw: &mut Draw) -> String {
    let parts = 1 + draw.below(2);
    let fragment: Vec<char> = text(draw, parts).chars().collect();
    let length = 1 + draw.below(fragment.len());
    let typed: String = fragment[..length].iter().collect();
    match draw.below(4) {
        0 => typed.to_uppercase(),
        1 => typed.to_lowercase(),
        2 => typed.nfd().collect(),
        _ => typed,
    }
}

async fn ids(state: &dyn StatePort, text: &str) -> Vec<JobId> {
    let filter = JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    };
    let query = JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: 1_000,
    };
    let found = state.find_jobs(&query).await.expect("find jobs").jobs;
    found.iter().map(|job| job.id).collect()
}

#[tokio::test]
async fn sqlite_and_the_memory_fake_find_the_same_jobs() {
    let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
    let jobs: Vec<JobRecord> = (0..JOBS).map(|n| generated(n, &mut draw)).collect();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &[QUEUE], &jobs).await;
    support::filled(&memory, &[QUEUE], &jobs).await;

    let mut found_any = 0;
    for _ in 0..QUERIES {
        let text = query(&mut draw);
        let expected = ids(&memory, &text).await;
        assert_eq!(ids(&sqlite, &text).await, expected, "text {text:?}");
        found_any += usize::from(!expected.is_empty());
    }

    assert!(found_any > QUERIES / 2, "only {found_any} queries found a job");
}
