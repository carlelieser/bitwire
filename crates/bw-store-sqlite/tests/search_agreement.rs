//! The SQLite store and the memory fake find the same jobs for generated
//! names, inputs, and queries. The generator is seeded, so every run
//! checks the same cases.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobMatch, JobQuery, JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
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

/// A seeded xorshift generator.
struct Draw(u64);

impl Draw {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let bound = u64::try_from(bound).expect("small");
        usize::try_from(self.0 % bound).expect("small")
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn text(&mut self, parts: usize) -> String {
        let mut text = String::new();
        for _ in 0..parts {
            text.push_str(self.pick(&FRAGMENTS));
            text.push_str(self.pick(&SEPARATORS));
        }
        text
    }
}

fn input(draw: &mut Draw) -> Locator {
    let path = draw.text(2);
    if draw.below(5) == 0 {
        let file = std::env::temp_dir().join(format!("f{path}"));
        return Locator::from_path(&file).expect("absolute path");
    }
    let host = draw.pick(&HOSTS);
    Locator::parse(&format!("https://{host}/{path}?q={}", draw.pick(&FRAGMENTS))).expect("URL")
}

fn job(n: u64, draw: &mut Draw) -> JobRecord {
    let parts = 1 + draw.below(4);
    JobRecord {
        id: JobId::from_parts(n + 1, u128::from(n)),
        queue: QUEUE,
        name: draw.text(parts),
        input: input(draw),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
        completion: None,
        ages_from: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        is_file_replaced: false,
        conflict: Default::default(),
    }
}

/// A fragment, or the start of one, as typed in another case or form.
fn query(draw: &mut Draw) -> String {
    let parts = 1 + draw.below(2);
    let fragment: Vec<char> = draw.text(parts).chars().collect();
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
        after: None,
        limit: 1_000,
    };
    let found = state.find_jobs(&query).await.expect("find jobs");
    found.iter().map(|job| job.id).collect()
}

async fn filled(state: &dyn StatePort, jobs: &[JobRecord]) {
    let main = QueueRecord {
        id: QUEUE,
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let mut writes = vec![StateWrite::PutQueue(main)];
    writes.extend(jobs.iter().cloned().map(StateWrite::put_job));
    state.commit(writes).await.expect("commit");
}

#[tokio::test]
async fn sqlite_and_the_memory_fake_find_the_same_jobs() {
    let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
    let jobs: Vec<JobRecord> = (0..JOBS).map(|n| job(n, &mut draw)).collect();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    filled(&sqlite, &jobs).await;
    filled(&memory, &jobs).await;

    let mut found_any = 0;
    for _ in 0..QUERIES {
        let text = query(&mut draw);
        let expected = ids(&memory, &text).await;
        assert_eq!(ids(&sqlite, &text).await, expected, "text {text:?}");
        found_any += usize::from(!expected.is_empty());
    }

    assert!(found_any > QUERIES / 2, "only {found_any} queries found a job");
}
