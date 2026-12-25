//! One connection: the range requests it makes for its segment.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::checksum::{Checksum, with_added};
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ContentDigests, JobRecord, Retry};
use bw_core::request::RequestOptions;

use super::Fetch;
use super::content_check::{ContentCheck, Opened};
use super::received::Received;
use super::response::Connection;
use super::segment::{Hold, Segment};
use crate::actor::Halt;
use crate::caps::Permit;
use crate::gateway::{Ask, Response};
use crate::halt::protocol_failure;
use crate::live::ConnectionStatus;

/// What a running connection holds: its segment, what it read, and its
/// place under the caps, until it ends.
pub(super) struct Lane {
    pub hold: Hold,
    pub read: Arc<Received>,
    pub permit: Permit,
}

/// What the coordinator knows about a running connection.
#[derive(Debug)]
pub(super) struct Link {
    pub segment: Arc<Segment>,
    pub read: Arc<Received>,
    pub opened_at: Instant,
    /// `read` at the last sample, and the speed since the one before.
    pub sampled: u64,
    pub bytes_per_second: u64,
    pub slow_since: Option<Instant>,
    /// Its range went to another connection; it ends at its next chunk.
    pub is_retired: bool,
    /// It races another connection over the same segment.
    pub is_racer: bool,
    /// How often its range was retried before it opened.
    pub retries: u32,
    /// Its range failed a content digest: it is kept from a split and
    /// asked for whole, so its check covers the bytes the failed one did.
    pub is_recheck: bool,
}

impl Link {
    pub fn new(segment: Arc<Segment>, opened_at: Instant, is_racer: bool) -> Self {
        Self {
            segment,
            read: Arc::new(Received::new(opened_at)),
            opened_at,
            sampled: 0,
            bytes_per_second: 0,
            slow_since: None,
            is_retired: false,
            is_racer,
            retries: 0,
            is_recheck: false,
        }
    }

    /// Stalled once nothing has arrived for `stall_after`, counted from the
    /// request until the first byte.
    pub fn status(&self, now: Instant, stall_after: Duration) -> ConnectionStatus {
        if now.saturating_duration_since(self.read.last_at()) >= stall_after {
            ConnectionStatus::Stalled
        } else if self.read.bytes() > 0 {
            ConnectionStatus::Downloading
        } else {
            ConnectionStatus::Connecting
        }
    }

    /// Bytes it fetched count as on disk: they were written, and passed
    /// any check of their response.
    pub fn has_progressed(&self) -> bool {
        self.read.settled() > 0
    }
}

/// Fetches the segment, one request at a time: the whole of it, or, once
/// the job has seen a content digest, one piece at a time, so a dropped
/// response costs at most a piece and each piece that passes counts.
/// A `Retry-After` quiets the job, and its host, before the lane, and so
/// the connection's permit, is let go: no request waiting for that permit,
/// nor another connection asking for its next piece, sends before it.
pub(super) async fn run(fetch: Arc<Fetch>, mut lane: Lane) -> Result<(), Halt> {
    let fetched = fetch_segment(&fetch, &mut lane).await;
    if let Err(Halt::Failure { failure, .. }) = &fetched {
        fetch.quiet.hold_back(failure, fetch.clock.now());
    }
    drop(lane);
    fetched
}

async fn fetch_segment(fetch: &Fetch, lane: &mut Lane) -> Result<(), Halt> {
    let Lane { hold, read, permit } = lane;
    let segment = hold.segment();
    let connection = Connection { fetch, segment, read };
    // Bytes kept from the start are a recheck's, asked for whole at first.
    let mut rechecked = hold.kept();
    for sent in 0_u64.. {
        // By piece, its first request too: a reply to another connection's
        // piece quiets the job at once, maybe after this one opened.
        let is_new = sent > 0 || is_by_piece(fetch);
        if is_new && fetch.quiet.until(fetch.clock.now()).is_some() {
            read.give_back(segment.take_rest());
            return Ok(());
        }
        let rest = segment.remaining();
        // A racer that starts after the last bytes were claimed has nothing to ask for.
        if rest.is_empty() {
            return Ok(());
        }
        let is_piece = is_by_piece(fetch);
        let asked = rechecked.take().map_or_else(
            || asked(fetch, &rest, is_piece),
            |end| rest.start..end.min(rest.end),
        );
        if is_piece {
            // Kept from a split until the headers show whether a check covers it.
            hold.keep(asked.end);
        }
        let mut response = open(fetch, permit, &asked).await?;
        let opened = connection
            .opened(hold, response.content_digests(), &asked)
            .await?;
        let Opened::Read(check) = opened else { continue };
        connection.copy(&mut *response, asked.start, check).await?;
        if segment.is_done() {
            return Ok(());
        }
        if segment.remaining().start < asked.end {
            return ended(fetch, segment);
        }
    }
    Ok(())
}

impl Connection<'_> {
    /// What to do with a response to a request for `asked`, from its headers.
    async fn opened(
        &self,
        hold: &Hold,
        digests: Option<&ContentDigests>,
        asked: &Range<u64>,
    ) -> Result<Opened, Halt> {
        let fetch = self.fetch;
        let Opened::Read(mut check) = ContentCheck::start(fetch, digests, asked).await? else {
            return Ok(Opened::AskAgain);
        };
        if check.is_some() {
            fetch.range_checks.saw_digests();
        }
        // Only a body from byte 0 holds the whole file; a resumed one holds its
        // rest, whose digest is neither kept nor checked.
        if let Some(whole) = check.take_if(|_| !fetch.can_split)
            && asked.start == 0
        {
            keep_whole_file(fetch, whole.as_whole_file()).await?;
        }
        let Some(check) = check else {
            hold.release();
            return Ok(Opened::Read(None));
        };
        if is_beyond_a_piece(fetch, &check) {
            return Ok(Opened::AskAgain);
        }
        hold.keep(asked.end);
        Ok(Opened::Read(Some(check)))
    }
}

/// Keeps the digests of a body that cannot be asked for in pieces as
/// checksums of the whole file, before any of its bytes count: they are
/// written as they arrive and the file is checked when it verifies.
async fn keep_whole_file(fetch: &Fetch, found: Vec<Checksum>) -> Result<(), Halt> {
    let keep = |job: &mut JobRecord| job.checksums = with_added(&job.checksums, &found);
    let jobs = &fetch.jobs;
    jobs.update(fetch.job, keep, Vec::new())
        .await
        .map(drop)
        .map_err(|_| Halt::Gone)
}

/// What to ask for of `rest`: the piece it starts in, or all of it.
fn asked(fetch: &Fetch, rest: &Range<u64>, is_piece: bool) -> Range<u64> {
    if !is_piece {
        return rest.clone();
    }
    let end = (rest.start / fetch.piece + 1).saturating_mul(fetch.piece);
    rest.start..end.min(rest.end)
}

/// Whether requests ask for one piece each: the job has seen a content
/// digest, still checks them, and can ask for ranges. Otherwise a request
/// is split like one with no check, as every request of a server that
/// sends no digest is.
fn is_by_piece(fetch: &Fetch) -> bool {
    fetch.can_split && fetch.range_checks.is_by_piece()
}

/// A checked response that covers more than a piece is closed before its
/// body is read, and asked for again a piece at a time: none of its bytes
/// would count before its end.
fn is_beyond_a_piece(fetch: &Fetch, check: &ContentCheck) -> bool {
    check.covered() > fetch.piece
}

async fn open<'p>(fetch: &Fetch, permit: &'p mut Permit, asked: &Range<u64>) -> Result<Response<'p>, Halt> {
    let ask = ask(fetch, asked);
    fetch.protocol.open(permit, ask).await.map_err(protocol_failure)
}

fn ask(fetch: &Fetch, asked: &Range<u64>) -> Ask {
    Ask {
        context: fetch.context.clone(),
        options: RequestOptions {
            proxy: fetch.settings.get().proxy.settings(),
            ..fetch.options.clone()
        },
        range: asked.clone(),
        validator: (asked.start > 0).then(|| fetch.validator.clone()).flatten(),
    }
}

/// A stream may end early only when the size is unknown.
fn ended(fetch: &Fetch, segment: &Segment) -> Result<(), Halt> {
    let rest = segment.remaining();
    if fetch.size.is_none() || rest.is_empty() {
        return Ok(());
    }
    let message = format!(
        "the server closed the range at byte {} of {}",
        rest.start, rest.end
    );
    Err(Halt::from(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        message,
    )))
}
