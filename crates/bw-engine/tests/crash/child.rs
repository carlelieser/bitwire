//! The engine process the kill loop starts and kills: the real engine on
//! SQLite, part files, and HTTP. It adds whichever downloads are missing,
//! then exits once every one is complete.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Ports, Settings};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_runtime::{BroadcastEvents, TokioClock};
use bw_store_sqlite::SqliteStore;
use url::Url;

/// The data folder; set only in the child process.
pub const DIR_VAR: &str = "BITWIRE_CRASH_CHILD_DIR";
/// The download URLs, one per line.
pub const URLS_VAR: &str = "BITWIRE_CRASH_CHILD_URLS";

pub fn database(dir: &Path) -> PathBuf {
    dir.join("bitwire.db")
}

pub fn downloads(dir: &Path) -> PathBuf {
    dir.join("downloads")
}

/// Runs the engine when this process is the child; returns at once otherwise.
pub fn run() {
    let Ok(dir) = std::env::var(DIR_VAR) else {
        return;
    };
    let urls: Vec<Url> = std::env::var(URLS_VAR)
        .expect("the parent passes the URLs")
        .lines()
        .map(|line| Url::parse(line).expect("a URL"))
        .collect();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(download(Path::new(&dir), &urls));
}

async fn download(dir: &Path, urls: &[Url]) {
    let store = SqliteStore::open(&database(dir)).expect("the store opens");
    let ports = Ports {
        state: Arc::new(store),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new().expect("client builds"))],
        clock: Arc::new(TokioClock),
        events: Arc::new(BroadcastEvents::new()),
    };
    let engine = Engine::start(ports, Settings::new(downloads(dir)))
        .await
        .expect("the engine starts");
    add_missing(&engine, urls).await;
    loop {
        let jobs = engine.jobs().await.expect("jobs");
        let is_done = jobs.len() == urls.len() && jobs.iter().all(|job| job.state == State::Complete);
        if is_done {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Adds the URLs no job has yet; a kill may have come between two adds.
async fn add_missing(engine: &Engine, urls: &[Url]) {
    let jobs = engine.jobs().await.expect("jobs");
    for url in urls {
        let locator = Locator::Url(url.clone());
        if jobs.iter().any(|job| job.input == locator) {
            continue;
        }
        let add = AddJob {
            input: locator,
            directory: None,
            queue: None,
        };
        engine.add(add).await.expect("add");
    }
}
