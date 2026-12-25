//! A session of its own means no controlling terminal, so the client's
//! terminal hang-up and `Ctrl-C` do not reach the engine. SIGHUP stays default,
//! so one a person runs in a terminal still ends with it.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

#[allow(unsafe_code, reason = "pre_exec has no safe form")]
pub(super) fn own_session(command: &mut Command) {
    let setsid = || match rustix::process::setsid() {
        Ok(_) => Ok(()),
        Err(errno) => Err(io::Error::from_raw_os_error(errno.raw_os_error())),
    };
    // SAFETY: a pre_exec closure runs between fork and exec, where only
    // async-signal-safe calls may be made; setsid is one, and the closure
    // allocates nothing.
    unsafe { command.pre_exec(setsid) };
}
