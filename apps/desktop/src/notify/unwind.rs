//! Code the system calls back into, which a panic must not unwind out of:
//! the system's own code is not Rust's, and still waits for its completion
//! handler.

use std::panic::AssertUnwindSafe;

/// Runs `body`, which `what` names; a panic in it ends here instead of in
/// the system's code, and the caller goes on to answer the system. Its
/// crash report, if one is kept, is of a panic caught, not known to be
/// fatal. The shell's own line names the callback by `what`, never the
/// panic's message; Rust's default panic hook, which the crash hook hands
/// each panic on to, still prints that message on stderr before this
/// returns (#301).
pub fn contained(what: &'static str, body: impl FnOnce()) {
    if bw_crash::caught(AssertUnwindSafe(body)).is_err() {
        crate::logged::failed(
            what,
            crate::logged::Why::Said("it panicked; the system is answered all the same"),
        );
    }
}
