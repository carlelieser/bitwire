//! Driving a call one epoch tick at a time, so a test sees the call yield
//! at each tick and end at its timeout before its guest runs again.

use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use bw_plugin_host::host::bindings::exports::bitwire::plugin::resolver::ResolveRequest;
use bw_plugin_host::host::{FaultKind, HostConfig, ResolverInstance};

use super::host::{Harness, expire};

/// A resolver's default timeout.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// Ticks delivered, each answered by a yield, before the clock moves.
const TICKS: usize = 3;

/// Fuel that ends a guest long before its timeout could, were nothing to
/// make it yield: with no fuel yields between, only epochs do.
pub fn backstop(fuel: u64) -> HostConfig {
    HostConfig {
        fuel_per_call: fuel,
        yield_interval: fuel,
    }
}

/// Polls `call` once.
pub async fn poll_once<F: Future + Unpin>(call: &mut F) -> Poll<F::Output> {
    std::future::poll_fn(|context| Poll::Ready(Pin::new(&mut *call).poll(context))).await
}

/// Runs `instance`'s `resolve` of `request` one tick at a time: after each
/// tick the call must have yielded before the next is delivered. Then the
/// clock moves past the timeout with no tick pending, and the call must
/// end before its guest runs again (PLUGINS §5: within one tick of its
/// timeout). A guest that does not yield at a tick, or that runs on after
/// its timeout, runs on to its fuel backstop, and a timeout never armed
/// fails at once, so a missing guard fails the test and never hangs it.
pub async fn timed_out(
    harness: &Harness,
    instance: &mut ResolverInstance,
    request: &ResolveRequest,
) -> FaultKind {
    let mut resolve = std::pin::pin!(instance.resolve(request));
    for tick in 0..=TICKS {
        if let Poll::Ready(answer) = poll_once(&mut resolve).await {
            let ended = answer.err().map(|fault| fault.kind);
            panic!("the call ended at tick {tick} without yielding: {ended:?}");
        }
        if tick < TICKS {
            harness.ticks.tick();
        }
    }
    expire(&harness.clock, TIMEOUT);
    match poll_once(&mut resolve).await {
        Poll::Ready(answer) => answer.expect_err("the call cannot return").kind,
        Poll::Pending => panic!("the call runs on past its timeout"),
    }
}
