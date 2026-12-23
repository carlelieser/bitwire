//! One guarded call into an instance: fresh fuel, a timeout on the
//! engine's clock, and a fault that discards the store.

use std::future::Future;
use std::time::Duration;

use bw_core::ports::ClockPort;
use wasmtime::Store;

use super::fault::{Fault, FaultKind};
use super::state::HostState;

/// The instance's store, or none once a fault discarded it.
pub type Slot = Option<Store<HostState>>;

/// Readies the store for a call to `source`: its fuel refilled and its
/// log count reset.
pub fn prepare<'a>(slot: &'a mut Slot, source: &str, fuel: u64) -> Result<&'a mut Store<HostState>, Fault> {
    let store = slot
        .as_mut()
        .ok_or_else(|| Fault::new(FaultKind::Discarded, "an earlier fault discarded this instance"))?;
    store
        .set_fuel(fuel)
        .map_err(|error| Fault::new(FaultKind::Trap, format!("{error:#}")))?;
    store.data_mut().begin_call(source);
    Ok(store)
}

/// What a call came to before its store is looked at again.
pub enum Outcome<T> {
    Returned(wasmtime::Result<T>),
    TimedOut(Duration),
}

/// Runs `call` until it returns or `timeout` passes on `clock`. A guest
/// that never returns still yields every few instructions of fuel, which
/// lets the timeout fire.
pub async fn race<T>(
    clock: &dyn ClockPort,
    timeout: Duration,
    call: impl Future<Output = wasmtime::Result<T>>,
) -> Outcome<T> {
    tokio::select! {
        biased;
        returned = call => Outcome::Returned(returned),
        () = clock.sleep(timeout) => Outcome::TimedOut(timeout),
    }
}

/// The call's result; on any fault the store is dropped, so the instance
/// never runs again.
pub fn settle<T>(slot: &mut Slot, outcome: Outcome<T>) -> Result<T, Fault> {
    let hit = slot.as_mut().and_then(|store| {
        store.data_mut().drain_output();
        store.data().limiter.hit()
    });
    let fault = match outcome {
        Outcome::Returned(Ok(value)) => {
            finish(slot, false);
            return Ok(value);
        }
        Outcome::Returned(Err(error)) => Fault::of_error(&error, hit),
        Outcome::TimedOut(timeout) => {
            Fault::new(FaultKind::Timeout, format!("the call ran past {timeout:?}"))
        }
    };
    finish(slot, true);
    *slot = None;
    Err(fault)
}

fn finish(slot: &mut Slot, is_fault: bool) {
    if let Some(store) = slot.as_mut() {
        store.data_mut().end_call(is_fault);
    }
}
