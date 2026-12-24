use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::ClockPort;
use wasmtime::{AsContext, CallHook, Store, StoreContextMut, StoreHookState, Trap};

use super::epoch::Ticker;
use super::fault::{Fault, FaultKind};
use super::state::{FUEL_PER_HOST_CALL, HostState};
use crate::activity::{CRASH_LOOP_FAULTS, FAULT_WINDOW};

pub type Slot = Option<Store<HostState>>;

/// A store whose last call was dropped before it settled never runs again.
pub fn is_runnable(slot: &Slot) -> bool {
    slot.as_ref().is_some_and(|store| !store.data().is_in_call())
}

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

pub enum Outcome<T> {
    Returned(wasmtime::Result<T>),
    TimedOut(Duration),
    Unguarded(String),
}

#[derive(Clone)]
pub struct Guard {
    clock: Arc<dyn ClockPort>,
    ticker: Ticker,
}

impl Guard {
    pub fn new(clock: Arc<dyn ClockPort>, ticker: Ticker) -> Self {
        Self { clock, ticker }
    }

    /// The timeout is looked at first, so once it is due the guest does not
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

pub fn settle<T>(slot: &mut Slot, outcome: Outcome<T>) -> Result<T, Fault> {
    let hit = slot.as_mut().and_then(|store| {
        store.data_mut().end_call();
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
        Outcome::Unguarded(reason) => return Err(Fault::new(FaultKind::Unguarded, reason)),
    };
    finish(slot, true);
    *slot = None;
    Err(fault)
}

fn finish(slot: &mut Slot, is_fault: bool) {
    if let Some(store) = slot.as_mut() {
        store.data_mut().record_call(is_fault);
    }
}
