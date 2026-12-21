//! A clipboard another program holds for a moment, as Windows' is while an
//! app copies: tried again a few times before it counts as a failure.

use std::time::Duration;

use bw_core::ports::ClockPort;

/// Another program has the clipboard open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy;

pub const ATTEMPTS: u32 = 5;
pub const PAUSE: Duration = Duration::from_millis(20);

/// `attempt`'s result once the clipboard is free, waiting [`PAUSE`] on
/// `clock` between tries; fails after [`ATTEMPTS`].
pub async fn retry<T>(
    clock: &dyn ClockPort,
    mut attempt: impl FnMut() -> Result<T, Busy>,
) -> Result<T, String> {
    for tried in 1..=ATTEMPTS {
        match attempt() {
            Ok(done) => return Ok(done),
            Err(Busy) if tried < ATTEMPTS => clock.sleep(PAUSE).await,
            Err(Busy) => {}
        }
    }
    Err("Another program is using the clipboard.".to_owned())
}
