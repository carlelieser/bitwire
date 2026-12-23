//! The engine's tick source runs on a thread of its own (ADR-0005): its
//! ticks arrive while a call holds the only worker of the async runtime,
//! which a source on the runtime would wait for.

use std::future::poll_fn;
use std::task::Poll;
use std::time::Duration;

use bw_plugin_host::host::{Epoch, ThreadTicker, EpochTicker};

/// Yields of the busy future before it gives up: far more than a thread
/// that ticks without waiting needs to be scheduled, and few enough that
/// a source that cannot tick fails the test within seconds.
const SPINS: u32 = 10_000_000;

fn has_ticked(epoch: &Epoch) -> bool {
    (0..SPINS).any(|_| {
        std::thread::yield_now();
        epoch.ticks() > 0
    })
}

#[test]
fn ticks_arrive_while_the_runtime_s_only_worker_is_held() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let epoch = Epoch::new(wasmtime::Engine::default());

    let has_seen_a_tick = runtime.block_on(async {
        let _ticking = ThreadTicker::new(Duration::ZERO)
            .start(epoch.clone())
            .expect("the source starts");
        // Never pending: the worker stays held until a tick is seen.
        poll_fn(|_| Poll::Ready(has_ticked(&epoch))).await
    });

    assert!(has_seen_a_tick, "no tick arrived while the worker was held");
}
