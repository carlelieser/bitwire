use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How `bitwired`'s line saying it listens begins; the rest of its words
/// may change, so the socket is read from the endpoint record instead.
const LISTENING: &str = "bitwired: listening";

/// The record a running engine writes in its data folder, naming its
/// endpoint as `socket <path>` (ARCHITECTURE §8.2; `bw_core::paths`).
const ENDPOINT_RECORD: &str = "data/rpc.endpoint";
const SOCKET: &str = "socket ";

pub const START_TIMEOUT: Duration = Duration::from_secs(30);

/// Killed when dropped, and so when its start fails after it was spawned.
pub struct Engine {
    child: Child,
    pub socket: PathBuf,
    pub token: String,
}

pub struct Launch<'a> {
    binary: &'a Path,
    folder: &'a Path,
    settings: Vec<String>,
    timeout: Duration,
}

impl<'a> Launch<'a> {
    pub fn new(binary: &'a Path, folder: &'a Path) -> Self {
        Self {
            binary,
            folder,
            settings: Vec::new(),
            timeout: START_TIMEOUT,
        }
    }

    #[must_use]
    pub fn settings(mut self, settings: &[&str]) -> Self {
        self.settings = settings.iter().map(|setting| (*setting).to_owned()).collect();
        self
    }

    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Its stderr goes on to this process's.
    pub fn start(self) -> Result<Engine, String> {
        let mut command = Command::new(self.binary);
        for (flag, name) in [
            ("--data-dir", "data"),
            ("--config-dir", "config"),
            ("--download-dir", "downloads"),
        ] {
            let path = self.folder.join(name);
            std::fs::create_dir_all(&path).map_err(|error| format!("create {}: {error}", path.display()))?;
            command.arg(flag).arg(path);
        }
        for setting in &self.settings {
            command.arg("--set").arg(setting);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let child = command
            .spawn()
            .map_err(|error| format!("start {}: {error}", self.binary.display()))?;
        // From here every way out drops the engine, which ends the process.
        let mut engine = Engine {
            child,
            socket: PathBuf::new(),
            token: String::new(),
        };
        engine.wait_for_listening(&self)?;
        Ok(engine)
    }
}

impl Engine {
    pub fn start(binary: &Path, folder: &Path, settings: &[&str]) -> Result<Self, String> {
        Launch::new(binary, folder).settings(settings).start()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    fn wait_for_listening(&mut self, launch: &Launch<'_>) -> Result<(), String> {
        let stderr = self.child.stderr.take().expect("stderr is piped");
        listening(stderr, launch.timeout).map_err(|error| format!("{}: {error}", launch.binary.display()))?;
        self.token = read(&launch.folder.join("data/rpc.token"))?.trim().to_owned();
        self.socket = recorded_socket(&launch.folder.join(ENDPOINT_RECORD))?;
        Ok(())
    }
}

fn read(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|error| format!("read {}: {error}", file.display()))
}

fn recorded_socket(record: &Path) -> Result<PathBuf, String> {
    let text = read(record)?;
    let line = text.trim_end_matches(['\r', '\n']);
    match line.strip_prefix(SOCKET).filter(|path| !path.is_empty()) {
        Some(path) => Ok(PathBuf::from(path)),
        None => Err(format!("{} names no socket: {text:?}", record.display())),
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Ends a process this run started; it may have ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A thread reads the lines, so a silent engine does not hold this.
pub fn listening(stderr: impl Read + Send + 'static, timeout: Duration) -> Result<(), String> {
    let (lines, receiver) = mpsc::channel();
    std::thread::spawn(move || relay(stderr, &lines));
    let deadline = Instant::now() + timeout;
    let mut said = String::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok(line) if line.starts_with(LISTENING) => return Ok(()),
            Ok(line) => said.push_str(&line),
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "did not listen within {} ms: {said}",
                    timeout.as_millis()
                ));
            }
            Err(RecvTimeoutError::Disconnected) => return Err(format!("ended before it listened: {said}")),
        }
    }
}

fn relay(stderr: impl Read, lines: &Sender<String>) {
    let mut reader = BufReader::new(stderr);
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
        if let Err(unread) = lines.send(std::mem::take(&mut line)) {
            // Nobody listens for lines any more: the engine's own output.
            let _ = std::io::copy(&mut unread.0.as_bytes(), &mut std::io::stderr());
            let _ = std::io::copy(&mut reader, &mut std::io::stderr());
            return;
        }
    }
}
