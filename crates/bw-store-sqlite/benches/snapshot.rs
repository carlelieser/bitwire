//! The list view's whole-row snapshot at 100,000 jobs (#467): the view
//! actor's `read_rounds` loop, `list_jobs` in rounds of 4,000 with the
//! default order and no filter, following the store's cursor. The links
//! are padded to about 200 bytes, as a signed one is. The store's
//! connection is one mutex shared by every `StatePort` call, so a write
//! issued through a second handle while 32 snapshots run at once waits
//! behind whichever round holds it; the write's p99 is reported too.
//! The snapshot time is the median of 7 runs.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bw_core::locator::Locator;
use bw_core::ports::{JobMatch, JobOrder, JobQuery, JobRecord, StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;
use tokio::runtime::Runtime;

mod support;

const JOBS: u64 = 100_000;
const ROUND: usize = 4_000;
const VIEWS: usize = 32;
const MAX_ROUNDS: usize = 1_000;

fn signed(mut job: JobRecord) -> JobRecord {
    let signature = format!(
        "{:0>140x}",
        u128::from(job.id.to_string().len() as u32) ^ 0xA5A5_5A5A
    );
    let link = format!("{}?signature={signature}", job.source.input);
    job.source.input = Locator::parse(&link).expect("URL");
    job
}

async fn snapshot(store: &SqliteStore) -> Result<u64, String> {
    let mut query = JobQuery {
        filter: JobMatch::default(),
        order: JobOrder::default(),
        after: None,
        limit: ROUND,
    };
    let mut seen: u64 = 0;
    for _ in 0..MAX_ROUNDS {
        let page = store
            .list_jobs(&query)
            .await
            .map_err(|error| format!("list_jobs: {error}"))?;
        seen += u64::try_from(page.items.len()).expect("small");
        match page.next {
            Some(next) => query.after = Some(next),
            None => return Ok(seen),
        }
    }
    Err("snapshot did not finish within the round cap".into())
}

fn fill_store(runtime: &Runtime) -> (tempfile::TempDir, SqliteStore) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bench.db")).expect("open");
    support::fill(&store, runtime, JOBS, signed);
    (dir, store)
}

fn measure_snapshot(runtime: &Runtime) {
    let (_dir, store) = fill_store(runtime);
    bench::per_run("store/view_snapshot_100k", || {
        runtime.block_on(async {
            let started = Instant::now();
            let seen = snapshot(&store).await.expect("snapshot");
            assert_eq!(seen, JOBS, "snapshot must see every job");
            started.elapsed()
        })
    });
}

fn measure_write_p99(runtime: &Runtime) {
    let (_dir, store) = fill_store(runtime);
    let latencies: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
    let writer_store = store.clone();
    let writer_latencies = Arc::clone(&latencies);
    let writer = std::thread::spawn(move || {
        let writer_runtime = Runtime::new().expect("writer runtime");
        writer_runtime.block_on(async {
            // One job committed over and over: the write path is the
            // point, the row's contents are not.
            let job = support::job(0, JOBS);
            loop {
                let started = Instant::now();
                let _ = writer_store
                    .commit(vec![StateWrite::PutJob(Box::new(job.clone()))])
                    .await;
                writer_latencies
                    .lock()
                    .expect("latencies")
                    .push(started.elapsed());
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
    });
    let handles: Vec<_> = (0..VIEWS)
        .map(|_| {
            let view_store = store.clone();
            std::thread::spawn(move || {
                let view_runtime = Runtime::new().expect("view runtime");
                view_runtime.block_on(async { snapshot(&view_store).await })
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("view thread").expect("snapshot");
    }
    drop(writer);
    let mut latencies = std::mem::take(&mut *latencies.lock().expect("latencies"));
    assert!(!latencies.is_empty(), "no write was timed");
    latencies.sort();
    let index = (latencies.len() * 99).div_ceil(100) - 1;
    let p99 = latencies[index.min(latencies.len() - 1)];
    bench::report(
        "store/write_p99_during_32_view_rebuilds",
        p99.as_secs_f64() * 1_000.0,
        "ms",
    );
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure_snapshot(&runtime);
    measure_write_p99(&runtime);
}
