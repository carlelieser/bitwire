//! Starting the engine for a client (ARCHITECTURE §2). An engine a client
//! started that ends with 3 found the data folder held, by an engine still
//! starting or by one on its way out, and only a new start tells which, so
//! the client starts it again after a pause until it holds the lock.

#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Windows starts the engine with it; tested on every system"
    )
)]
mod breakaway;
#[cfg(unix)]
mod detach;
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
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "Windows starts the engine in it; tested on every system")
)]
mod system_folder;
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

/// Starts `program` as the engine of the `data` and `config` folders.
#[derive(Clone, Copy, Debug)]
pub struct Launcher<'a> {
    pub program: &'a Path,
    pub data: &'a Path,
    pub config: &'a Path,
}

impl Launcher<'_> {
    /// Starts the engine, which makes and checks the data folder: the
    /// client makes no folder, as only the engine makes the data folder
    /// (ARCHITECTURE §9.1). The engine works in a folder that is always
    /// there and never the client's, so it never holds the client's working
    /// folder, such as one on a removable drive: the root folder on Unix,
    /// the user's temporary folder on Windows. Nothing on its stdin and
    /// stdout, its stderr kept for the client to read why it did not start,
    /// and nothing else of this process's open files or pipes. Detached
    /// from the client whatever started it, so a terminal's hang-up,
    /// `Ctrl-C`, or closed console does not end it: in a session of its
    /// own on Unix, with no console and out of the client's job where the
    /// job allows it on Windows (ARCHITECTURE §2).
    pub fn spawn(&self) -> Result<Started, StartError> {
        let spawned = process::spawn(self);
        let (process, stderr) =
            spawned.map_err(|error| StartError::spawning(self.program.to_owned(), error))?;
        let said = std::thread::spawn(move || keep(stderr));
        Ok(Started {
            process,
            said: Some(said),
            #[cfg(any(test, feature = "test-hooks"))]
            collected: None,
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
    #[cfg(any(test, feature = "test-hooks"))]
    collected: Option<std::sync::mpsc::Sender<()>>,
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

    /// Leaves it to end on its own, and collects its exit once it has: at
    /// once when it already ended, else on a thread of its own. It is never
    /// ended here, so an engine that outlives its client runs on (#443).
    pub fn reap(mut self) {
        if let Ok(Some(_)) = self.try_wait() {
            self.tell_collected();
            return;
        }
        std::thread::spawn(move || {
            let waited = self.wait();
            if waited.is_ok() {
                self.tell_collected();
            }
            waited
        });
    }

    /// Test hook: told once [`Started::reap`] has collected the exit; closed
    /// unsent if it could not.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn collected(&mut self) -> std::sync::mpsc::Receiver<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        self.collected = Some(sender);
        receiver
    }

    fn tell_collected(&mut self) {
        #[cfg(any(test, feature = "test-hooks"))]
        if let Some(collected) = self.collected.take() {
            // Unsent only when the test no longer listens.
            let _ = collected.send(());
        }
    }

    /// The first [`KEPT`] bytes it said on stderr, waiting until it closed
    /// it; empty when they could not be read, and after the first call.
    pub fn said(&mut self) -> String {
        let said = self.said.take().and_then(|said| said.join().ok()?.ok());
        said.unwrap_or_default()
    }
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
