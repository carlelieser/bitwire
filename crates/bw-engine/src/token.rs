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
    let mut file = replace_private(&paths::token(data_dir))?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    Ok(token)
}

/// Writes where the engine listens to `record`; an endpoint a record cannot
/// hold is no record, so clients look where they would without one.
pub fn record_endpoint(record: &Path, endpoint: &Endpoint) -> io::Result<()> {
    let Some(text) = endpoint.record() else {
        return remove_if_present(record);
    };
    let mut file = replace_private(record)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Removes the files the engine left for its clients, by name and never
/// following a link, so a clean stop leaves nothing stale and a leaked
/// token dies with the engine (#565). Each that stays is a line for the
/// log, `client_file_left <name>`, with no path.
pub fn remove_left(data_dir: &Path) -> Vec<String> {
    let left = [
        (paths::TOKEN, paths::token(data_dir)),
        (paths::ENDPOINT_RECORD, paths::endpoint_record(data_dir)),
    ];
    left.into_iter()
        .filter_map(|(name, path)| {
            let error = remove_if_present(&path).err()?;
            Some(format!("client_file_left {name}: {error}"))
        })
        .collect()
}

/// A new owner-only file at `path`, open for writing, in place of any file
/// there: one this engine did not just make keeps whatever access it had.
pub(crate) fn replace_private(path: &Path) -> io::Result<File> {
    remove_if_present(path)?;
    bw_private::create_file_private(path)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
