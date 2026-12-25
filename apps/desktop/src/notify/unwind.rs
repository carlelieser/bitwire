//! A panic must not unwind into the system's code, which still waits for its completion handler.

use std::panic::AssertUnwindSafe;

/// The log line names the callback by `what`, never the panic's message; the
/// default panic hook still prints that on stderr (#301).
pub fn contained(what: &'static str, body: impl FnOnce()) {
    if bw_crash::caught(AssertUnwindSafe(body)).is_err() {
        crate::logged::failed(
            what,
            crate::logged::Why::Said("it panicked; the system is answered all the same"),
        );
    }
}
