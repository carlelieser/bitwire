//! What a running engine leaves for its clients in the data folder: the
//! session token, 32 random bytes, hex encoded, owner-only, replaced on
//! every engine start so a leaked token dies with the engine; and the
//! endpoint it listens on.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use bw_core::paths::{self, Endpoint};

const TOKEN_BYTES: usize = 32;

pub fn rotate(data_dir: &Path) -> io::Result<String> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let mut file = open_private(&paths::token(data_dir))?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    Ok(token)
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
pub(crate) fn open_private(path: &Path) -> io::Result<File> {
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
