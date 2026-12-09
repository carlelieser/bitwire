//! What the kill loop checks after each run: blocks the store calls done
//! are right on disk, no request fetched such a block again, and little
//! progress was lost.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Instant;

use bw_core::ports::StatePort;
use bw_core::segment::{BLOCK_SIZE, SegmentMap};
use bw_store_sqlite::SqliteStore;
use bw_testkit::server::FaultServer;
use bytes::Bytes;

use crate::child::{database, downloads};

/// Which blocks of each download the store calls done, by URL path.
#[derive(Default)]
pub struct Snapshot {
    done: HashMap<String, Vec<bool>>,
}

impl Snapshot {
    pub async fn read(dir: &Path) -> Self {
        let store = SqliteStore::open(&database(dir)).expect("the store opens");
        let mut done = HashMap::new();
        for job in store.jobs(None).await.expect("jobs") {
            let bw_core::locator::Locator::Url(url) = &job.input else {
                continue;
            };
            let Some(resource) = store
                .resources(job.id)
                .await
                .expect("resources")
                .into_iter()
                .next()
            else {
                continue;
            };
            let (Some(size), Some(bytes)) =
                (resource.size, store.segment_map(resource.id).await.expect("map"))
            else {
                continue;
            };
            let map = SegmentMap::decode(size, &bytes).expect("a stored map decodes");
            done.insert(url.path().to_owned(), blocks(&map));
        }
        Self { done }
    }

    pub fn completed_bytes(&self) -> u64 {
        let blocks: usize = self
            .done
            .values()
            .map(|blocks| blocks.iter().filter(|is_done| **is_done).count())
            .sum();
        blocks as u64 * BLOCK_SIZE
    }
}

fn blocks(map: &SegmentMap) -> Vec<bool> {
    let mut done = vec![true; usize::try_from(map.block_count()).expect("fits")];
    for range in map.missing() {
        let first = range.start / BLOCK_SIZE;
        let last = range.end.div_ceil(BLOCK_SIZE);
        for block in first..last {
            done[usize::try_from(block).expect("fits")] = false;
        }
    }
    done
}

/// One run of the engine, from start to kill.
pub struct Run {
    started: Instant,
    requests: usize,
    sent: u64,
}

impl Run {
    pub fn begin(server: &FaultServer) -> Self {
        Self {
            started: Instant::now(),
            requests: server.requests().len(),
            sent: server.bytes_sent(),
        }
    }
}

/// The checks over a run, against the snapshot taken before it.
pub struct Checker {
    pub body: Bytes,
    pub dir: PathBuf,
    /// Connections that may each lose a partly written block.
    pub connections: u64,
}

impl Checker {
    /// Checks a finished or killed run; returns the snapshot after it.
    pub async fn check(&self, server: &FaultServer, run: &Run, before: &Snapshot) -> Snapshot {
        let after = Snapshot::read(&self.dir).await;
        self.no_done_block_fetched_again(server, run, before);
        self.new_blocks_are_on_disk(before, &after);
        self.little_progress_lost(server, run, before, &after);
        after
    }

    fn no_done_block_fetched_again(&self, server: &FaultServer, run: &Run, before: &Snapshot) {
        for request in &server.requests()[run.requests..] {
            let Some(range) = request.range.as_deref().and_then(parse_range) else {
                continue;
            };
            let Some(done) = before.done.get(&request.path) else {
                continue;
            };
            let end = range.1.unwrap_or(self.body.len() as u64 - 1);
            let first = usize::try_from(range.0 / BLOCK_SIZE).expect("fits");
            let last = usize::try_from(end / BLOCK_SIZE).expect("fits");
            let refetched = done[first..=last.min(done.len() - 1)]
                .iter()
                .any(|is_done| *is_done);
            assert!(
                !refetched,
                "{} fetched {:?} again, though it was checkpointed",
                request.path, request.range
            );
        }
    }

    fn new_blocks_are_on_disk(&self, before: &Snapshot, after: &Snapshot) {
        for (path, done) in &after.done {
            let earlier = before.done.get(path);
            let fresh: Vec<usize> = (0..done.len())
                .filter(|block| done[*block] && !earlier.is_some_and(|earlier| earlier[*block]))
                .collect();
            if fresh.is_empty() {
                continue;
            }
            let mut file =
                std::fs::File::open(self.file_for(path)).expect("a download with done blocks has a file");
            for block in fresh {
                self.block_matches(&mut file, path, block);
            }
        }
    }

    fn block_matches(&self, file: &mut std::fs::File, path: &str, block: usize) {
        let start = block * BLOCK_SIZE as usize;
        let end = (start + BLOCK_SIZE as usize).min(self.body.len());
        let mut bytes = vec![0; end - start];
        file.seek(SeekFrom::Start(start as u64)).expect("seek");
        file.read_exact(&mut bytes).expect("read a done block");
        assert!(
            bytes == self.body[start..end],
            "{path}: block {block} is checkpointed but wrong on disk"
        );
    }

    /// The part file, or the finished file if the kill came after the move.
    fn file_for(&self, path: &str) -> PathBuf {
        let name = path.trim_start_matches('/');
        let part = downloads(&self.dir).join(format!("{name}.bwpart"));
        if part.exists() {
            part
        } else {
            downloads(&self.dir).join(name)
        }
    }

    /// Bytes sent but not checkpointed stay within 2 s of the run's rate,
    /// plus one partly written block per connection.
    fn little_progress_lost(&self, server: &FaultServer, run: &Run, before: &Snapshot, after: &Snapshot) {
        let sent = server.bytes_sent() - run.sent;
        let gained = after.completed_bytes().saturating_sub(before.completed_bytes());
        let lost = sent.saturating_sub(gained);
        let seconds = run.started.elapsed().as_secs_f64().max(0.001);
        let allowed = 2.0 * sent as f64 / seconds + (self.connections * BLOCK_SIZE) as f64;
        assert!(
            lost as f64 <= allowed,
            "the run lost {lost} bytes; at most {allowed:.0} may be lost"
        );
    }
}

/// `bytes=a-b` or `bytes=a-`; `None` for the probe's `bytes=0-0`.
fn parse_range(header: &str) -> Option<(u64, Option<u64>)> {
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    let start = start.parse().ok()?;
    let end = if end.is_empty() {
        None
    } else {
        Some(end.parse().ok()?)
    };
    (end != Some(0)).then_some((start, end))
}
