use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, Semaphore};

/// One way to misbehave on one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Close the connection after sending this many body bytes.
    DropAfter(u64),
    /// Send this many body bytes, pause, then send the rest.
    StallAfter { bytes: u64, pause: Duration },
    /// Serve the range shifted forward by this many bytes; `Content-Range`
    /// reports what was actually sent.
    WrongRange { shift: u64 },
    /// Change the resource's ETag before responding; it stays changed.
    ChangeEtag(String),
    /// Answer `429 Too Many Requests` with `Retry-After` in seconds.
    TooManyRequests { retry_after: Duration },
    /// Flip every bit of the byte at this offset of the resource.
    CorruptByte { offset: u64 },
    /// Ignore `Range` and answer `200` with the whole body.
    IgnoreRange,
    /// Answer with this status and an empty body.
    Status(u16),
    /// Send this many body bytes, then each later frame only as the gate
    /// lets it through.
    Held { after: u64, gate: Gate },
    /// Send the response headers, a redirect's too, only once the gate
    /// lets a frame through.
    HeldHeaders(Gate),
    /// Answer as [`Fault::TooManyRequests`] once the gate lets a frame through.
    HeldTooManyRequests { retry_after: Duration, gate: Gate },
}

/// Where the server holds a response until the test lets it go: one body
/// frame per [`Gate::release`], or the rest at once after [`Gate::open`].
/// Clones are the same gate.
#[derive(Clone, Debug)]
pub struct Gate {
    frames: Arc<Semaphore>,
    holding: Arc<Notify>,
}

impl Gate {
    pub fn new() -> Self {
        Self {
            frames: Arc::new(Semaphore::new(0)),
            holding: Arc::new(Notify::new()),
        }
    }

    pub fn release(&self, frames: usize) {
        self.frames.add_permits(frames);
    }

    pub fn open(&self) {
        self.frames.close();
    }

    /// Completes once the server holds a response here.
    pub async fn held(&self) {
        self.holding.notified().await;
    }

    /// Waits for the next frame to be let through; true once the gate is open.
    pub(super) async fn pass(&self) -> bool {
        if self.frames.available_permits() == 0 && !self.frames.is_closed() {
            self.holding.notify_one();
        }
        match self.frames.acquire().await {
            Ok(permit) => {
                permit.forget();
                false
            }
            Err(_closed) => true,
        }
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

/// Faults compare equal when they hold at the same gate.
impl PartialEq for Gate {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.frames, &other.frames)
    }
}

impl Eq for Gate {}
