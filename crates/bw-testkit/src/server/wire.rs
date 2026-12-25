//! What a response body waits on instead of real time: the server's clock,
//! and the connection's flushes; and what it tells the server's counts.

use std::fmt;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

use super::State;
use crate::fakes::ManualClock;

/// The clock timed faults, the rate cap and the link wait on, and when the
/// server started on it. Until a test gives the server one it is a manual
/// clock that nothing advances.
pub(super) struct Timing {
    pub clock: Arc<dyn ClockPort>,
    origin: Instant,
}

impl Timing {
    pub(super) fn new(clock: Arc<dyn ClockPort>) -> Self {
        let origin = clock.now();
        Self { clock, origin }
    }

    pub(super) fn since_start(&self) -> Duration {
        self.clock.now().saturating_duration_since(self.origin)
    }
}

impl Default for Timing {
    fn default() -> Self {
        Self::new(Arc::new(ManualClock::new(Timestamp(0))))
    }
}

impl fmt::Debug for Timing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Timing")
    }
}

/// What one response body waits on, and the server it counts in.
#[derive(Clone)]
pub(super) struct Wire {
    pub clock: Arc<dyn ClockPort>,
    pub flushes: Flushes,
    pub state: State,
    /// The path asked for, whose source counts the bytes.
    pub path: String,
}

impl Wire {
    /// Counts `bytes` of body handed to the connection.
    pub(super) fn sent(&self, bytes: usize) {
        let bytes = bytes as u64;
        let mut shared = self.state.lock().expect("fault server lock");
        shared.tally(|connections| connections.body_bytes += bytes);
        if let Some(source) = shared.sources.get_mut(&self.path) {
            source.bytes += bytes;
        }
    }

    /// Waits until the server's shaped link lets `bytes` more through.
    pub(super) async fn shape(&self, bytes: usize) {
        let wait = {
            let mut shared = self.state.lock().expect("fault server lock");
            let now = self.clock.now();
            let link = shared.link.as_mut();
            link.map(|link| link.take(now, bytes as u64))
        };
        if let Some(wait) = wait.filter(|wait| !wait.is_zero()) {
            let _pacing = self.pacing();
            self.clock.sleep(wait).await;
        }
    }

    /// Counts the response as waiting on the rate cap until dropped.
    pub(super) fn pacing(&self) -> Pacing {
        let mut shared = self.state.lock().expect("fault server lock");
        shared.tally(|connections| connections.pacing += 1);
        Pacing(Arc::clone(&self.state))
    }
}

/// A response waiting on the rate cap.
pub(super) struct Pacing(State);

impl Drop for Pacing {
    fn drop(&mut self) {
        let mut shared = self.0.lock().expect("fault server lock");
        shared.tally(|connections| connections.pacing -= 1);
    }
}

/// Counts the flushes a connection has finished, so a body can wait for
/// the bytes it handed over to reach the socket.
#[derive(Clone, Debug)]
pub(super) struct Flushes(watch::Receiver<u64>);

impl Flushes {
    /// Completes when a flush that starts after this call is first polled
    /// has finished, or when the connection is gone. Polled where the
    /// server asks for the next frame, that flush is the one that writes
    /// the frames before it.
    pub(super) async fn next(mut self) {
        let seen = *self.0.borrow_and_update();
        let _ = self.0.wait_for(|count| *count > seen).await;
    }
}

/// A connection's stream that counts its finished flushes.
pub(super) struct Flushing<S> {
    inner: S,
    flushes: watch::Sender<u64>,
}

pub(super) fn track<S>(stream: S) -> (Flushing<S>, Flushes) {
    let (flushes, receiver) = watch::channel(0);
    (
        Flushing {
            inner: stream,
            flushes,
        },
        Flushes(receiver),
    )
}

impl<S: AsyncRead + Unpin> AsyncRead for Flushing<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Flushing<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let flushed = Pin::new(&mut self.inner).poll_flush(cx);
        if matches!(flushed, Poll::Ready(Ok(()))) {
            self.flushes.send_modify(|count| *count += 1);
        }
        flushed
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
