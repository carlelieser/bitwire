//! Monotonic within a process so jobs added in the same instant keep their order.

use std::sync::Mutex;

use bw_core::ports::ClockPort;

const RANDOM_BITS: u128 = (1 << 80) - 1;

static LAST: Mutex<(u64, u128)> = Mutex::new((0, 0));

pub(crate) fn id<T>(clock: &dyn ClockPort, build: fn(u64, u128) -> T) -> T {
    let millis = u64::try_from(clock.wall().0).unwrap_or(0).saturating_mul(1_000);
    let mut last = LAST.lock().expect("id generator lock");
    let next = if millis > last.0 {
        (millis, fastrand::u128(..) & RANDOM_BITS)
    } else {
        (last.0, (last.1 + 1) & RANDOM_BITS)
    };
    *last = next;
    build(next.0, next.1)
}
