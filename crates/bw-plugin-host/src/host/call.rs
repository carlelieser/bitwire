//! One guarded call into an instance: fresh fuel, a timeout on the
//! engine's clock, and a fault that discards the store.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::ClockPort;
use wasmtime::{AsContext, CallHook, Store, StoreContextMut, StoreHookState, Trap};

use super::epoch::Ticker;
use super::fault::{Fault, FaultKind};
use super::state::{FUEL_PER_HOST_CALL, HostState};

/// The instance's store, or none once a fault discarded it.
pub type Slot = Option<Store<HostState>>;

/// Whether the instance may run again: it has a store, and no call on it
/// was dropped before it settled (PLUGINS §5).
pub fn is_runnable(slot: &Slot) -> bool {
    slot.as_ref().is_some_and(|store| !store.data().is_in_call())
}

/// Readies the store for a call to `source`: its fuel refilled, its epoch
/// deadline one tick away, and its log and host work counted afresh. A
/// store whose last call was dropped part way is discarded instead.
pub fn prepare<'a>(slot: &'a mut Slot, source: &str, fuel: u64) -> Result<&'a mut Store<HostState>, Fault> {
    if !is_runnable(slot) {
        *slot = None;
    }
    let store = slot.as_mut().ok_or_else(|| {
        Fault::new(
            FaultKind::Discarded,
            "an earlier fault or unfinished call discarded this instance",
        )
    })?;
    store
        .set_fuel(fuel)
        .map_err(|error| Fault::new(FaultKind::Trap, format!("{error:#}")))?;
    store.set_epoch_deadline(1);
    store.data_mut().begin_call(source);
    Ok(store)
}

/// Takes the host work charged so far off the store's fuel, so the guest
/// runs on only with what is left; a charge past the fuel left traps as
/// out of fuel. Only an import's own wrapper can, as it holds the store.
pub fn take_host_work(store: &mut StoreContextMut<'_, HostState>) -> wasmtime::Result<()> {
    let charged = std::mem::take(&mut store.data_mut().charged);
    let left = store.get_fuel()?;
    let Some(rest) = left.checked_sub(charged) else {
        return Err(wasmtime::Error::new(Trap::OutOfFuel));
    };
    store.set_fuel(rest)
}

/// Charges each host import against the call's fuel, and checks what is
/// charged and not yet taken against the fuel left. The imports that do
/// host work take it themselves ([`take_host_work`]); the fixed cost of
/// any other import waits for the next of those.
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
    /// The ticker could not start, or the host has dropped, so the call
    /// never ran.
    Unguarded(String),
}

/// What ends a call that runs too long: the timeout on the engine's
/// clock, and the epoch ticker that makes the guest yield so it is seen.
#[derive(Clone)]
pub struct Guard {
    clock: Arc<dyn ClockPort>,
    ticker: Ticker,
}

impl Guard {
    pub fn new(clock: Arc<dyn ClockPort>, ticker: Ticker) -> Self {
        Self { clock, ticker }
    }

    /// Runs `call` until it returns or `timeout` passes on the clock. The
    /// guest yields at every epoch tick, which the ticker moves while the
    /// call is in flight, and each yield lets the timeout be seen. The
    /// timeout is looked at first, so once it is due the guest does not
    /// run again.
    pub async fn race<T>(
        &self,
        timeout: Duration,
        call: impl Future<Output = wasmtime::Result<T>>,
    ) -> Outcome<T> {
        let _in_flight = match self.ticker.enter() {
            Ok(in_flight) => in_flight,
            Err(error) => return Outcome::Unguarded(format!("the call has no epoch ticker: {error}")),
        };
        tokio::select! {
            biased;
            () = self.clock.sleep(timeout) => Outcome::TimedOut(timeout),
            returned = call => Outcome::Returned(returned),
        }
    }
}

/// The call's result; on any fault the store is dropped, so the instance
/// never runs again. A call that never ran leaves the instance as it was.
pub fn settle<T>(slot: &mut Slot, outcome: Outcome<T>) -> Result<T, Fault> {
    let hit = slot.as_mut().and_then(|store| {
        store.data_mut().end_call();
        store.data_mut().drain_output();
        store.data().limiter.hit()
    });
    let fault = match outcome {
        Outcome::Returned(Ok(value)) => return Ok(value),
        Outcome::Returned(Err(error)) => Fault::of_error(&error, hit),
        Outcome::TimedOut(timeout) => {
            Fault::new(FaultKind::Timeout, format!("the call ran past {timeout:?}"))
        }
        Outcome::Unguarded(reason) => return Err(Fault::new(FaultKind::Unguarded, reason)),
    };
    *slot = None;
    Err(fault)
}
