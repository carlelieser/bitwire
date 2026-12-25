//! A `bitwired` with folders of its own, as a run measures it.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};

/// What `bitwired` prints once it listens, before the socket's path.
const LISTENING: &str = "bitwired: listening on ";

/// A running engine, killed when dropped.
pub struct Engine {
    child: Child,
    pub socket: PathBuf,
    pub token: String,
}

impl Engine {
    /// Starts `binary` with its data, settings and download folders under
    /// `folder`, setting each of `settings` (`<key>=<value>`); returns once
    /// it listens. Its stderr goes on to this process's.
    pub fn start(binary: &Path, folder: &Path, settings: &[&str]) -> Result<Self, String> {
        let mut command = Command::new(binary);
        for (flag, name) in [
            ("--data-dir", "data"),
            ("--config-dir", "config"),
            ("--download-dir", "downloads"),
        ] {
            let path = folder.join(name);
            std::fs::create_dir_all(&path).map_err(|error| format!("create {}: {error}", path.display()))?;
            command.arg(flag).arg(path);
        }
        for setting in settings {
            command.arg("--set").arg(setting);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("start {}: {error}", binary.display()))?;
        let stderr = child.stderr.take().expect("stderr is piped");
        let socket = listening(stderr).map_err(|error| format!("{}: {error}", binary.display()))?;
        let token_file = folder.join("data/rpc.token");
        let token = std::fs::read_to_string(&token_file)
            .map_err(|error| format!("read {}: {error}", token_file.display()))?;
        Ok(Self {
            child,
            socket,
            token: token.trim().to_owned(),
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Ends a process this run started; it may have ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The socket the engine names once it listens; what it says after that
/// is passed on to this process's stderr.
fn listening(stderr: ChildStderr) -> Result<PathBuf, String> {
    let mut lines = BufReader::new(stderr);
    let mut said = String::new();
    loop {
        let start = said.len();
        let read = lines.read_line(&mut said).map_err(|error| error.to_string())?;
        if read == 0 {
            return Err(format!("ended before it listened: {said}"));
        }
        if let Some(socket) = said[start..].strip_prefix(LISTENING) {
            let socket = PathBuf::from(socket.trim_end());
            std::thread::spawn(move || std::io::copy(&mut lines, &mut std::io::stderr()));
            return Ok(socket);
        }
    }
}
