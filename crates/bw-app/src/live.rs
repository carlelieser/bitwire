//! What a job has on disk and in flight, for the detail pane: its written
//! ranges and its connections.

use std::ops::Range;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::segment::SegmentMap;

use crate::progress::between;
use crate::{AppError, Engine, hosts};

/// Where a connection is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// Requested, and no byte has arrived yet.
    Connecting,
    Downloading,
    /// Open, and nothing has arrived for `connections.stall_after`.
    Stalled,
    /// Its range waits out a backoff before it reopens.
    Retrying,
}

/// One connection of a running job, open or waiting to retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub status: ConnectionStatus,
    /// The bytes it has still to fetch.
    pub remaining: Range<u64>,
    pub bytes_per_second: u64,
    /// It races another connection over the same range.
    pub is_racer: bool,
    /// How often its range was retried after a failure, since it last made
    /// progress.
    pub retries: u32,
}

/// A job's open connections, which all fetch from the job's one source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenConnections {
    /// The source's host, with its port when it is not the scheme's
    /// default; `None` for inputs that are not URLs.
    pub host: Option<String>,
    pub connections: Vec<ConnectionInfo>,
    /// How many connections the job aims for now; `None` unless it is
    /// downloading over ranges.
    pub target: Option<usize>,
    /// The connection count learned for the host (`HostProfile`); `None`
    /// when none is stored or it expired.
    pub host_limit: Option<usize>,
}

/// The bytes of a job's file that are written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segments {
    /// `None` while the size is unknown.
    pub size: Option<u64>,
    /// In order, not touching.
    pub complete: Vec<Range<u64>>,
    /// Blocks dropped after failing a per-chunk checksum and not written
    /// again; in order, not touching.
    pub failed: Vec<Range<u64>>,
}

impl Engine {
    /// Live while the job runs, else as last stored.
    pub async fn segments(&self, id: JobId) -> Result<Segments, AppError> {
        let job = self.job(id).await?;
        let shared = &self.core.shared;
        if let Some(progress) = shared.checkpointer.progress(id) {
            let coverage = progress.coverage();
            return Ok(Segments {
                size: job.total_bytes,
                complete: coverage.complete(),
                failed: coverage.failed(),
            });
        }
        let resource = shared.jobs.state.resources(id).await?.into_iter().next();
        let Some(resource) = resource.filter(|_| job.state != State::Complete) else {
            return Ok(prefix(&job));
        };
        let stored = shared.jobs.state.segment_map(resource.id).await?;
        let map = resource
            .size
            .zip(stored)
            .and_then(|(size, bytes)| SegmentMap::decode(size, &bytes).ok());
        Ok(map.map_or_else(
            || prefix(&job),
            |map| Segments {
                size: Some(map.size()),
                complete: between(&map.missing(), map.size()),
                failed: map.failed(),
            },
        ))
    }

    /// The job's connections; none unless it is downloading.
    pub async fn connections(&self, id: JobId) -> Result<OpenConnections, AppError> {
        let job = self.job(id).await?;
        let shared = &self.core.shared;
        let progress = shared.checkpointer.progress(id);
        let host_limit = match hosts::key(&job.input) {
            Some(key) => hosts::learned_connections(shared, &key).await,
            None => None,
        };
        Ok(OpenConnections {
            host: host(&job.input),
            target: progress.as_ref().and_then(|progress| progress.target()),
            connections: progress.map(|progress| progress.links()).unwrap_or_default(),
            host_limit,
        })
    }
}

fn host(input: &Locator) -> Option<String> {
    let Locator::Url(url) = input else {
        return None;
    };
    let host = url.host_str()?;
    Some(
        url.port()
            .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}")),
    )
}

/// The job's completed bytes, taken as one run from the start.
fn prefix(job: &JobRecord) -> Segments {
    Segments {
        size: job.total_bytes,
        complete: std::iter::once(0..job.completed_bytes)
            .filter(|range| !range.is_empty())
            .collect(),
        failed: Vec::new(),
    }
}
