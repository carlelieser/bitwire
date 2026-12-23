//! One guarded call into an instance: fresh fuel, a timeout on the
//! engine's clock, and a fault that discards the store.

use std::future::Future;
use std::time::Duration;

use bw_core::ports::ClockPort;
use wasmtime::{AsContext, CallHook, Store, StoreHookState, Trap};

use super::epoch::Ticker;
use crate::activity::{CRASH_LOOP_FAULTS, FAULT_WINDOW};
use super::fault::{Fault, FaultKind};
use super::state::{FUEL_PER_HOST_CALL, HostState};

/// The instance's store, or none once a fault discarded it.
pub type Slot = Option<Store<HostState>>;

/// Readies the store for a call to `source`: its fuel refilled, its epoch
/// deadline one tick away, and its log and host work counted afresh.
pub fn prepare<'a>(slot: &'a mut Slot, source: &str, fuel: u64) -> Result<&'a mut Store<HostState>, Fault> {
    let store = slot
        .as_mut()
        .ok_or_else(|| Fault::new(FaultKind::Discarded, "an earlier fault discarded this instance"))?;
    if store.data().is_crash_looping() {
        let reason = format!("it faulted {CRASH_LOOP_FAULTS} times in {FAULT_WINDOW:?}");
        return Err(Fault::new(FaultKind::CrashLoop, reason));
    }
    store
        .set_fuel(fuel)
        .map_err(|error| Fault::new(FaultKind::Trap, format!("{error:#}")))?;
    store.set_epoch_deadline(1);
    store.data_mut().begin_call(source);
    Ok(store)
}

/// Charges each host import, and the bytes its host work handled, against
/// the call's fuel: a call is out of fuel once the guest's spending and
/// the host's together pass its budget.
pub fn charge_host_work(mut state: StoreHookState<'_, HostState>, hook: CallHook) -> wasmtime::Result<()> {
    match hook {
        CallHook::CallingHost => {
            let charged = &mut state.data_mut().charged;
            *charged = charged.saturating_add(FUEL_PER_HOST_CALL);
        }
        CallHook::ReturningFromHost => {}
        _ => return Ok(()),
    }
    let left = state.as_context().get_fuel()?;
    if state.data().charged > left {
        return Err(wasmtime::Error::new(Trap::OutOfFuel));
    }
    Ok(())
}

/// What a call came to before its store is looked at again.
pub enum Outcome<T> {
    Returned(wasmtime::Result<T>),
    TimedOut(Duration),
}

/// Runs `call` until it returns or `timeout` passes on `clock`. The guest
/// yields at every epoch tick, which `ticker` moves while the call is in
/// flight, and each yield lets the timeout be seen.
pub async fn race<T>(
    (clock, ticker): (&dyn ClockPort, &Ticker),
    timeout: Duration,
    call: impl Future<Output = wasmtime::Result<T>>,
) -> Outcome<T> {
    let _in_flight = ticker.enter();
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
