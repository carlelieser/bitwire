use std::io;
use std::time::Duration;

use bytes::Bytes;
use http::Response;
use http::StatusCode;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, StreamBody};
use hyper::body::Frame;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;

use super::{Fault, Gate};

pub(super) type Body = BoxBody<Bytes, io::Error>;

/// Bytes per body frame, so drops and stalls land mid-body.
const FRAME_LEN: usize = 1024;

/// How one response body goes out: its fault, and the rate cap.
pub(super) struct Sending {
    pub fault: Option<Fault>,
    pub rate: Option<u64>,
    /// The response's content digests are of other bytes.
    pub is_digest_wrong: bool,
}

type Sender = mpsc::Sender<Result<Frame<Bytes>, io::Error>>;

pub(super) fn stream(body: Bytes, sending: Sending) -> Body {
    let (sender, receiver) = mpsc::channel(4);
    let cut = match &sending.fault {
        Some(
            Fault::DropAfter(bytes) | Fault::StallAfter { bytes, .. } | Fault::Held { after: bytes, .. },
        ) => Some(index(*bytes).min(body.len())),
        _ => None,
    };
    tokio::spawn(async move {
        let mut pace = Pace::new(sending.rate);
        let Some(cut) = cut else {
            send(&sender, body, &mut pace).await;
            return;
        };
        if !send(&sender, body.slice(..cut), &mut pace).await {
            return;
        }
        let rest = body.slice(cut..);
        if let Some(Fault::Held { gate, .. }) = &sending.fault {
            send_held(&sender, rest, gate).await;
        } else if misbehave(sending.fault.as_ref(), &sender).await {
            send(&sender, rest, &mut pace).await;
        }
    });
    StreamBody::new(ReceiverStream::new(receiver)).boxed()
}

/// Holds a body to its rate cap: each frame waits until the bytes sent so
/// far are no ahead of `rate` per second since the first.
struct Pace {
    rate: Option<u64>,
    started: Instant,
    sent: u64,
}

impl Pace {
    fn new(rate: Option<u64>) -> Self {
        Self {
            rate,
            started: Instant::now(),
            sent: 0,
        }
    }

    async fn after(&mut self, bytes: usize) {
        self.sent += bytes as u64;
        if let Some(rate) = self.rate.filter(|rate| *rate > 0) {
            let due = Duration::from_secs_f64(self.sent as f64 / rate as f64);
            tokio::time::sleep_until(self.started + due).await;
        }
    }
}

/// Sends `body` in frames; returns whether the client is still reading.
async fn send(sender: &Sender, body: Bytes, pace: &mut Pace) -> bool {
    for frame in body.chunks(FRAME_LEN) {
        if sender
            .send(Ok(Frame::data(Bytes::copy_from_slice(frame))))
            .await
            .is_err()
        {
            return false;
        }
        pace.after(frame.len()).await;
    }
    true
}

/// Sends `body` in frames, each once the gate lets it through.
async fn send_held(sender: &Sender, body: Bytes, gate: &Gate) {
    let mut is_open = false;
    for frame in body.chunks(FRAME_LEN) {
        is_open = is_open || gate.pass().await;
        if sender
            .send(Ok(Frame::data(Bytes::copy_from_slice(frame))))
            .await
            .is_err()
        {
            return;
        }
    }
}

/// How long a drop waits so bytes already sent reach the socket first.
const FLUSH_GRACE: Duration = Duration::from_millis(50);

/// Drops or stalls; returns whether to keep sending.
async fn misbehave(fault: Option<&Fault>, sender: &Sender) -> bool {
    if let Some(Fault::StallAfter { pause, .. }) = fault {
        tokio::time::sleep(*pause).await;
        return true;
    }
    tokio::time::sleep(FLUSH_GRACE).await;
    let dropped = io::Error::new(io::ErrorKind::ConnectionReset, "injected drop");
    let _ = sender.send(Err(dropped)).await;
    false
}

pub(super) fn empty(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(stream(
        Bytes::new(),
        Sending {
            fault: None,
            rate: None,
            is_digest_wrong: false,
        },
    ));
    *response.status_mut() = status;
    response
}

pub(super) fn index(offset: u64) -> usize {
    usize::try_from(offset).expect("test bodies fit in memory")
}
