//! Whose the program answering at the engine's endpoint is, asked before
//! a client writes anything to it (A-167): on Unix the socket's peer
//! credentials (`getpeereid` on macOS and the BSDs, `SO_PEERCRED` on
//! Linux, as tokio reads them); on Windows the pipe server's process and
//! the user of its token.

use std::io;

/// A connection to the engine's endpoint, before anything is sent on it.
#[cfg(unix)]
pub type Connection = tokio::net::UnixStream;
/// A connection to the engine's endpoint, before anything is sent on it.
#[cfg(windows)]
pub type Connection = tokio::net::windows::named_pipe::NamedPipeClient;

/// Tells whose the program at the other end of a connection is.
pub trait PeerCheck {
    /// Whether it runs as the user this process runs as.
    fn is_this_users(&self, connection: &Connection) -> io::Result<bool>;
}

/// The system's own answer.
pub struct ThisUser;

#[cfg(unix)]
impl PeerCheck for ThisUser {
    fn is_this_users(&self, connection: &Connection) -> io::Result<bool> {
        let peer = connection.peer_cred()?.uid();
        Ok(peer == rustix::process::geteuid().as_raw())
    }
}

/// A server whose process or token another user's rights keep closed is
/// not this user's.
#[cfg(windows)]
impl PeerCheck for ThisUser {
    fn is_this_users(&self, connection: &Connection) -> io::Result<bool> {
        let server = server_process(connection)?;
        match bw_private::process_user_sid(server) {
            Ok(user) => Ok(user == bw_private::current_user_sid()?),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "GetNamedPipeServerProcessId has no safe wrapper")]
fn server_process(connection: &Connection) -> io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;

    let mut id = 0;
    // SAFETY: the handle is the open pipe `connection` holds past the
    // call, which writes one process id.
    let is_read = unsafe { GetNamedPipeServerProcessId(connection.as_raw_handle(), &mut id) } != 0;
    if is_read {
        Ok(id)
    } else {
        Err(io::Error::last_os_error())
    }
}
