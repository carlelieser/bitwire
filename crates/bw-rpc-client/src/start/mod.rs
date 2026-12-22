//! Starting the engine for a client (ARCHITECTURE §2). An engine a client
//! started that ends with 3 found the data folder held, by an engine still
//! starting or by one on its way out, and only a new start tells which, so
//! the client starts it again after a pause until it holds the lock.

mod error;
#[cfg(unix)]
mod inherit;
#[cfg_attr(unix, path = "process/unix.rs")]
#[cfg_attr(windows, path = "process/windows.rs")]
mod process;
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Windows starts the engine with it; tested on every system"
    )
)]
mod quote;
mod wait;

use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::Path;
use std::process::ExitStatus;
use std::thread::JoinHandle;
use std::time::Duration;

use bw_core::exit::Refusal;

pub use error::StartError;
pub use wait::{Pace, Turn, Wait};

/// How long a client waits before it starts the engine again.
pub const RESTART_PAUSE: Duration = Duration::from_millis(500);
/// What a client keeps of what the engine says on stderr; the rest is
/// read and dropped, so a chatty engine never blocks on a full pipe.
pub const KEPT: u64 = 8 * 1024;

/// Whether an engine that ended with `code` before it listened is started
/// again: another engine held its data folder.
pub fn is_started_again(code: Option<i32>) -> bool {
    code.and_then(Refusal::of_status) == Some(Refusal::AlreadyRunning)
}

/// What starts the engine, which decides how it is detached from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parent {
    /// A command run in a terminal: the engine runs in a process group of
    /// its own, and with no console on Windows, so the terminal's `Ctrl-C`
    /// and hang-up, and closing its console, do not reach it.
    Terminal,
    /// The desktop app: on Windows the engine opens no console window.
    App,
}

/// Starts `program` as the engine of the `data` and `config` folders.
#[derive(Clone, Copy, Debug)]
pub struct Launcher<'a> {
    pub program: &'a Path,
    pub data: &'a Path,
    pub config: &'a Path,
    pub parent: Parent,
}

impl Launcher<'_> {
    /// Starts the engine in the data folder, which it creates, so the
    /// engine never holds the client's working folder, such as one on a
    /// removable drive: nothing on its stdin and stdout, its stderr kept
    /// for the client to read why it did not start, and nothing else of
    /// this process's open files or pipes.
    pub fn spawn(&self) -> Result<Started, StartError> {
        create_data_folder(self.data).map_err(|error| StartError::DataFolder {
            folder: self.data.to_owned(),
            error,
        })?;
        let spawned = process::spawn(self);
        let (process, stderr) =
            spawned.map_err(|error| StartError::spawning(self.program.to_owned(), error))?;
        let said = std::thread::spawn(move || keep(stderr));
        Ok(Started {
            process,
            said: Some(said),
        })
    }

    fn arguments(&self) -> [&OsStr; 4] {
        [
            "--data-dir".as_ref(),
            self.data.as_os_str(),
            "--config-dir".as_ref(),
            self.config.as_os_str(),
        ]
    }
}

/// An engine process a client started.
pub struct Started {
    process: process::Process,
    said: Option<JoinHandle<io::Result<String>>>,
}

impl Started {
    pub fn id(&self) -> u32 {
        self.process.id()
    }

    /// How it ended, once it has; `None` while it runs.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.process.try_wait()
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.process.wait()
    }

    /// Ends it and collects its exit.
    pub fn kill(&mut self) -> io::Result<()> {
        self.process.kill()
    }

    /// The first [`KEPT`] bytes it said on stderr, waiting until it closed
    /// it; empty when they could not be read, and after the first call.
    pub fn said(&mut self) -> String {
        let said = self.said.take().and_then(|said| said.join().ok()?.ok());
        said.unwrap_or_default()
    }
}

/// Owner-only, as the engine keeps it.
fn create_data_folder(data: &Path) -> io::Result<()> {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(data)
}

fn keep(mut stderr: impl Read) -> io::Result<String> {
    let mut kept = Vec::new();
    (&mut stderr).take(KEPT).read_to_end(&mut kept)?;
    io::copy(&mut stderr, &mut io::sink())?;
    Ok(String::from_utf8_lossy(&kept).into_owned())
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
