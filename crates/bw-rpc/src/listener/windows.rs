//! A named pipe that only the user and SYSTEM may open, that refuses
//! remote clients, and whose clients are checked to run as the user.
#![allow(
    unsafe_code,
    reason = "a pipe's security attributes and its client's process id have no safe wrapper"
)]

use std::io;
use std::os::windows::io::AsRawHandle;

use bw_core::paths::Endpoint;
use bw_private::UserSid;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;

use super::Connection;
use super::same_user::is_owners;

#[cfg(test)]
mod tests;

pub struct Inner {
    name: String,
    owner: UserSid,
    next: NamedPipeServer,
}

/// An instance of the pipe, owner-only from the call that makes it.
fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    let mut security = bw_private::pipe_security()?;
    let mut options = ServerOptions::new();
    options.first_pipe_instance(first).reject_remote_clients(true);
    // SAFETY: the attributes, and the descriptor they point at, live in
    // `security` past the call, which only reads them.
    unsafe { options.create_with_security_attributes_raw(name, security.as_mut_ptr()) }
}

pub fn bind(endpoint: &Endpoint) -> io::Result<Inner> {
    let Endpoint::Pipe(name) = endpoint else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Unix sockets are not used on Windows",
        ));
    };
    Ok(Inner {
        name: name.clone(),
        owner: bw_private::current_user_sid()?,
        next: create(name, true)?,
    })
}

/// Accepts the next client running as the same user as the engine; any
/// other is dropped before a byte is read.
pub async fn accept(inner: &mut Inner) -> io::Result<Box<dyn Connection>> {
    loop {
        inner.next.connect().await?;
        let connected = std::mem::replace(&mut inner.next, create(&inner.name, false)?);
        let client = client_process(&connected).and_then(bw_private::process_user_sid);
        if is_owners(client, &inner.owner)? {
            return Ok(Box::new(connected));
        }
    }
}

fn client_process(pipe: &NamedPipeServer) -> io::Result<u32> {
    let mut id = 0;
    // SAFETY: the handle is the open pipe `pipe` holds past the call,
    // which writes one process id.
    let is_read = unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut id) } != 0;
    if is_read {
        Ok(id)
    } else {
        Err(io::Error::last_os_error())
    }
}
