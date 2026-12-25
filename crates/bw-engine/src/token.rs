//! What a running engine leaves for its clients in the data folder: two
//! tokens, each 32 random bytes, hex encoded, owner-only, replaced on every
//! engine start so a leaked one dies with the engine (the session token,
//! which allows every scope, and the capture token, which allows `capture`
//! alone; ARCHITECTURE §9.1); and the endpoint it listens on.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use bw_core::own_path::OwnPath;
use bw_core::paths::{self, Endpoint};

use crate::start_error::{StartError, io_error};

const TOKEN_BYTES: usize = 32;

/// The secrets one start leaves; not `Debug`, so never shown.
pub struct Tokens {
    pub session: String,
    pub capture: String,
}

/// Replaces both tokens in `data_dir` with new ones that differ.
pub fn rotate(data_dir: &OwnPath) -> Result<Tokens, StartError> {
    let session_file = data_dir.join(paths::TOKEN);
    let session = replace(session_file.full(), "").map_err(io_error("write", session_file))?;
    let capture_file = data_dir.join(paths::CAPTURE_TOKEN);
    let capture = replace(capture_file.full(), &session).map_err(io_error("write", capture_file))?;
    Ok(Tokens { session, capture })
}

/// Writes a new token to `path`, one that is not `other`.
fn replace(path: &Path, other: &str) -> io::Result<String> {
    let mut token = new_token()?;
    while token == other {
        token = new_token()?;
    }
    let mut file = open_private(path)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    Ok(token)
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Writes where the engine listens to `record`; an endpoint a record cannot
/// hold is no record, so clients look where they would without one.
pub fn record_endpoint(record: &Path, endpoint: &Endpoint) -> io::Result<()> {
    let Some(text) = endpoint.record() else {
        return match std::fs::remove_file(record) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    let mut file = open_private(record)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Opens `path` for writing, truncated, readable by the owner only. On
/// Windows the data folder's inherited ACL already limits it to the user.
fn open_private(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        let file = options.open(path)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }
    #[cfg(not(unix))]
    {
        options.open(path)
    }
}
