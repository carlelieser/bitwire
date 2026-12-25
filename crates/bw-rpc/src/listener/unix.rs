//! A Unix domain socket, `0600` in a private folder, peer UID checked.

use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;

use bw_core::paths::Endpoint;
use bw_private::Refusal;
use tokio::net::UnixListener;

use super::Connection;

pub struct Inner {
    listener: UnixListener,
    owner: u32,
    path: PathBuf,
}

pub fn bind(endpoint: &Endpoint) -> io::Result<Inner> {
    let Endpoint::Socket(path) = endpoint else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "named pipes exist only on Windows",
        ));
    };
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "socket path has no folder"))?;
    bw_private::ensure_dir_private(parent).map_err(refused)?;
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    let owner = fs::metadata(path)?.uid();
    Ok(Inner {
        listener,
        owner,
        path: path.clone(),
    })
}

/// The socket's folder refused by `bw-private`, as the system's error.
fn refused(refusal: Refusal) -> io::Error {
    let reason = match refusal {
        Refusal::NotMade(error) | Refusal::NotPrivate(error) => return error,
        Refusal::ForeignOwner => "it belongs to another user",
        Refusal::ForeignLinkAbove { .. } => "a link on the way to it belongs to another user",
        Refusal::NotKept => "its volume can't keep it private",
        Refusal::OthersCanChange => "other users can change it",
    };
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the socket's folder is refused: {reason}"),
    )
}

/// Accepts the next client running as the same user as the engine.
pub async fn accept(inner: &mut Inner) -> io::Result<Box<dyn Connection>> {
    loop {
        let (stream, _) = inner.listener.accept().await?;
        if stream.peer_cred()?.uid() == inner.owner {
            return Ok(Box::new(stream));
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
