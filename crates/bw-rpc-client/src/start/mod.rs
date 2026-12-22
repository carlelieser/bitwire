//! Starting the engine for a client (ARCHITECTURE §2). An engine a client
//! started that ends with 3 found the data folder held, by an engine still
//! starting or by one on its way out, and only a new start tells which, so
//! the client starts it again after a pause until it holds the lock.

mod inherit;

use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use bw_core::exit::Refusal;

/// How long a client waits before it starts the engine again.
pub const RESTART_PAUSE: Duration = Duration::from_millis(500);

/// Whether an engine that ended with `code` before it listened is started
/// again: another engine held its data folder.
pub fn is_started_again(code: Option<i32>) -> bool {
    code.and_then(Refusal::of_status) == Some(Refusal::AlreadyRunning)
}

/// The command that starts `program` as the engine of the `data` and
/// `config` folders, in the data folder, which it creates, so the engine
/// never holds the client's working folder, such as one on a removable
/// drive: nothing on its stdin and stdout, its stderr piped for the client
/// to read why it did not start, and nothing else of this process's open
/// files or pipes.
pub fn command(program: &Path, data: &Path, config: &Path) -> io::Result<Command> {
    create_data_folder(data)?;
    let mut command = Command::new(program);
    command
        .arg("--data-dir")
        .arg(data)
        .arg("--config-dir")
        .arg(config)
        .current_dir(data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    inherit::standard_streams_only(&mut command)?;
    Ok(command)
}

/// Owner-only, as the engine keeps it.
fn create_data_folder(data: &Path) -> io::Result<()> {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder
        .create(data)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", data.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_engine_that_found_the_folder_held_is_started_again() {
        assert!(is_started_again(Some(3)));
        assert!(!is_started_again(Some(78)));
        assert!(!is_started_again(Some(1)));
        assert!(!is_started_again(None));
    }
}
