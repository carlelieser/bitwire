//! The WASI a plugin sees (PLUGINS §5 "WASI base"): no arguments, no
//! environment, no stdin, no preopened directories, and no sockets or
//! name lookups. Clocks read the engine's injected clock; stdout and
//! stderr go to the plugin log through a bounded buffer.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;
use tokio::io::AsyncWrite;
use wasmtime_wasi::cli::AsyncStdoutStream;
use wasmtime_wasi::{HostMonotonicClock, HostWallClock, WasiCtx, WasiCtxBuilder};

/// Bytes of stdout and stderr kept between drains; more is dropped.
pub const OUTPUT_BYTES: usize = 16 * 1024;
/// The most bytes one `get-random-bytes` call may ask for; more traps.
pub const MAX_RANDOM_BYTES: u64 = 64 * 1024;

/// What the guest wrote to stdout and stderr since the last drain.
#[derive(Clone, Debug, Default)]
pub struct Output(Arc<Mutex<Vec<u8>>>);

impl Output {
    /// Takes what was written, leaving the buffer empty.
    pub fn drain(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().expect("plugin output lock"))
    }
}

impl AsyncWrite for Output {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, bytes: &[u8]) -> Poll<std::io::Result<usize>> {
        let mut buffer = self.0.lock().expect("plugin output lock");
        let room = OUTPUT_BYTES.saturating_sub(buffer.len());
        buffer.extend_from_slice(&bytes[..bytes.len().min(room)]);
        Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

struct Wall(Arc<dyn ClockPort>);

impl HostWallClock for Wall {
    fn resolution(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn now(&self) -> Duration {
        Duration::from_secs(u64::try_from(self.0.wall().0).unwrap_or(0))
    }
}

struct Monotonic {
    clock: Arc<dyn ClockPort>,
    start: Instant,
}

impl HostMonotonicClock for Monotonic {
    fn resolution(&self) -> u64 {
        1
    }

    fn now(&self) -> u64 {
        let elapsed = self.clock.now().saturating_duration_since(self.start);
        u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
    }
}

/// A WASI context with nothing ambient in it; `output` receives stdout and stderr.
pub fn context(clock: &Arc<dyn ClockPort>, output: &Output) -> WasiCtx {
    let mut builder = WasiCtxBuilder::new();
    builder
        .stdout(AsyncStdoutStream::new(OUTPUT_BYTES, output.clone()))
        .stderr(AsyncStdoutStream::new(OUTPUT_BYTES, output.clone()))
        .max_random_size(MAX_RANDOM_BYTES)
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false)
        .socket_addr_check(|_, _| Box::pin(async { false }))
        .wall_clock(Wall(Arc::clone(clock)))
        .monotonic_clock(Monotonic {
            clock: Arc::clone(clock),
            start: clock.now(),
        });
    builder.build()
}
