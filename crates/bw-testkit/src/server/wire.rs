//! What a response body waits on instead of real time: the server's clock,
//! and the connection's flushes.

use std::fmt;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

use crate::fakes::ManualClock;

/// The clock timed faults and the rate cap wait on. Until a test gives the
/// server one it is a manual clock that nothing advances.
pub(super) struct Timing(pub Arc<dyn ClockPort>);

impl Default for Timing {
    fn default() -> Self {
        Self(Arc::new(ManualClock::new(Timestamp(0))))
    }
}

impl fmt::Debug for Timing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Timing")
    }
}

/// What one response body waits on.
#[derive(Clone)]
pub(super) struct Wire {
    pub clock: Arc<dyn ClockPort>,
    pub flushes: Flushes,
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
