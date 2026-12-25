use std::io;
use std::mem;
use std::ops::Range;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::stream;
use http::Response;
use http::StatusCode;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Empty, StreamBody};
use hyper::body::Frame;

use super::wire::{Flushes, Wire};
use super::{Fault, Gate, Generated};

pub(super) type Body = UnsyncBoxBody<Bytes, io::Error>;

/// Bytes per frame of a held body, so drops and stalls land mid-body.
const FRAME_LEN: usize = 1024;
/// Bytes per frame of a generated body: a full TLS record.
const GENERATED_FRAME_LEN: usize = 16 * 1024;

/// The bytes a response body sends: held, or made from a seed as sent.
pub(super) enum Source {
    Stored(Bytes),
    Generated {
        content: Generated,
        start: u64,
        len: usize,
    },
}

impl Source {
    fn len(&self) -> usize {
        match self {
            Self::Stored(bytes) => bytes.len(),
            Self::Generated { len, .. } => *len,
        }
    }

    fn slice(&self, range: Range<usize>) -> Bytes {
        match self {
            Self::Stored(bytes) => bytes.slice(range),
            Self::Generated { content, start, .. } => {
                content.read(start + range.start as u64..start + range.end as u64)
            }
        }
    }

    fn frame_len(&self) -> usize {
        match self {
            Self::Stored(_) => FRAME_LEN,
            Self::Generated { .. } => GENERATED_FRAME_LEN,
        }
    }
}

/// How one response body goes out: its fault, and the rate cap.
pub(super) struct Sending {
    pub fault: Option<Fault>,
    pub rate: Option<u64>,
    /// The response's content digests are of other bytes.
    pub is_digest_wrong: bool,
    pub wire: Wire,
}

type Item = Result<Frame<Bytes>, io::Error>;

/// A body that produces each frame when the connection asks for it, so
/// everything it waits for is an event on the clock, a gate, or a flush.
pub(super) fn stream(body: Source, sending: Sending) -> Body {
    let cut = match &sending.fault {
        Some(
            Fault::DropAfter(bytes) | Fault::StallAfter { bytes, .. } | Fault::Held { after: bytes, .. },
        ) => Some(index(*bytes).min(body.len())),
        _ => None,
    };
    let frames = Frames {
        body,
        at: 0,
        cut,
        is_cut: false,
        is_open: false,
        owed: 0,
        pace: Pace::new(sending.rate, sending.wire.clone()),
        fault: sending.fault,
        wire: sending.wire,
    };
    StreamBody::new(stream::unfold(frames, Frames::next)).boxed_unsync()
}

struct Frames {
    body: Source,
    at: usize,
    cut: Option<usize>,
    /// The fault at the cut has been applied.
    is_cut: bool,
    /// The gate of a held body has opened for good.
    is_open: bool,
    /// Bytes of the last frame the pace has not yet waited for.
    owed: usize,
    pace: Pace,
    fault: Option<Fault>,
    wire: Wire,
}

impl Frames {
    async fn next(mut self) -> Option<(Item, Self)> {
        self.pace.after(mem::take(&mut self.owed)).await;
        if self.cut == Some(self.at) && !self.is_cut {
            self.is_cut = true;
            if let Some(reset) = self.misbehave().await {
                self.at = self.body.len();
                return Some((Err(reset), self));
            }
        }
        if self.at >= self.body.len() {
            return None;
        }
        self.wait_at_gate().await;
        let frame = self.take_frame();
        self.wire.shape(self.owed).await;
        // Counted once the link has released it, not when it is made.
        self.wire.sent(self.owed);
        Some((Ok(frame), self))
    }

    /// Stalls on the clock, or drops once what was sent has been flushed to
    /// the socket; returns the error that ends a dropped body.
    async fn misbehave(&mut self) -> Option<io::Error> {
        match &self.fault {
            Some(Fault::StallAfter { pause, .. }) => {
                self.wire.clock.sleep(*pause).await;
                None
            }
            Some(Fault::DropAfter(_)) => {
                Flushes::next(self.wire.flushes.clone()).await;
                Some(io::Error::new(io::ErrorKind::ConnectionReset, "injected drop"))
            }
            _ => None,
        }
    }

    /// After the cut, a held body lets each frame through only as the gate does.
    async fn wait_at_gate(&mut self) {
        let Some(Fault::Held { gate, .. }) = &self.fault else {
            return;
        };
        if self.is_open || self.cut.is_some_and(|cut| self.at < cut) {
            return;
        }
        let gate: Gate = gate.clone();
        self.is_open = gate.pass().await;
    }

    fn take_frame(&mut self) -> Frame<Bytes> {
        let limit = match self.cut {
            Some(cut) if self.at < cut => cut,
            _ => self.body.len(),
        };
        let end = (self.at + self.body.frame_len()).min(limit);
        let frame = self.body.slice(self.at..end);
        self.owed = frame.len();
        self.at = end;
        Frame::data(frame)
    }
}

/// Holds a body to its rate cap: each frame waits until the bytes sent so
/// far are no ahead of `rate` per second since the first.
struct Pace {
    rate: Option<u64>,
    wire: Wire,
    started: Instant,
    sent: u64,
}

impl Pace {
    fn new(rate: Option<u64>, wire: Wire) -> Self {
        Self {
            rate,
            started: wire.clock.now(),
            wire,
            sent: 0,
        }
    }

    async fn after(&mut self, bytes: usize) {
        self.sent += bytes as u64;
        let Some(rate) = self.rate.filter(|rate| *rate > 0 && bytes > 0) else {
            return;
        };
        let due = Duration::from_secs_f64(self.sent as f64 / rate as f64);
        let behind = self.wire.clock.now().saturating_duration_since(self.started);
        if let Some(wait) = due.checked_sub(behind) {
            let _pacing = self.wire.pacing();
            self.wire.clock.sleep(wait).await;
        }
    }
}

pub(super) fn empty(status: StatusCode) -> Response<Body> {
    let body = Empty::<Bytes>::new()
        .map_err(|never| match never {})
        .boxed_unsync();
    let mut response = Response::new(body);
    *response.status_mut() = status;
    response
}

pub(super) fn index(offset: u64) -> usize {
    usize::try_from(offset).expect("test bodies fit in memory")
}
