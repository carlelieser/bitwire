//! The data folder's instance id (A-105): 128 random bits written once,
//! owner-only as the session token is, and read at every later start. It
//! names the engine's proxy password in the credential store, so two data
//! folders never share one. A file that does not hold an id is replaced
//! by a new one, which names no password: a saved one is then not found
//! and the proxy asks for a sign-in again.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use bw_core::instance::InstanceId;
use bw_core::paths;

use crate::token::replace_private;

pub fn read_or_create(data_dir: &Path) -> io::Result<InstanceId> {
    let path = paths::instance(data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => {
            if let Some(id) = InstanceId::parse(&text) {
                return Ok(id);
            }
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Err(_) => {}
    }
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    let id = InstanceId::from_bytes(bytes);
    let mut file = replace_private(&path)?;
    file.write_all(id.to_string().as_bytes())?;
    file.sync_all()?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_written_once_and_read_back_at_each_start() {
        let folder = tempfile::tempdir().expect("folder");

        let first = read_or_create(folder.path()).expect("first start");
        let second = read_or_create(folder.path()).expect("second start");

        assert_eq!(first, second);
        let other = tempfile::tempdir().expect("folder");
        assert_ne!(read_or_create(other.path()).expect("another folder"), first);
    }

    #[test]
    fn a_file_that_holds_no_id_is_replaced_by_one() {
        let folder = tempfile::tempdir().expect("folder");
        fs::write(paths::instance(folder.path()), "not an id").expect("written");

        let id = read_or_create(folder.path()).expect("start");

        let text = fs::read_to_string(paths::instance(folder.path())).expect("read");
        assert_eq!(InstanceId::parse(&text), Some(id));
    }

    #[cfg(unix)]
    #[test]
    fn the_id_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("folder");

        read_or_create(folder.path()).expect("start");

        let metadata = fs::metadata(paths::instance(folder.path())).expect("metadata");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }
}
