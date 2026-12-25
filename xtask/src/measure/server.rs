use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

const PATH: &str = "/bench.bin";

pub struct BenchServer {
    child: Child,
    stdout: BufReader<ChildStdout>,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Served {
    pub bytes: u64,
    pub peak_open: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Content {
    pub size: u64,
    pub seed: u64,
}

impl Content {
    fn args(self) -> [String; 4] {
        [
            "--size".into(),
            self.size.to_string(),
            "--seed".into(),
            self.seed.to_string(),
        ]
    }
}

impl BenchServer {
    pub fn start(binary: &Path, content: Content, rate: u64) -> Result<Self, String> {
        let mut child = Command::new(binary)
            .arg("serve")
            .args(content.args())
            .args(["--rate", &rate.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("start {}: {error}", binary.display()))?;
        let stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
        // From here every way out drops the server, which ends the process.
        let mut server = Self {
            child,
            stdout,
            url: String::new(),
        };
        server.url = next_line(&mut server.stdout)?;
        Ok(server)
    }

    pub fn finish(mut self) -> Result<Served, String> {
        drop(self.child.stdin.take());
        let line = next_line(&mut self.stdout)?;
        parse_counts(&line)
    }
}

impl Drop for BenchServer {
    fn drop(&mut self) {
        // Ends a process this run started; it may have ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The server's counts line: `{"sources":{"/bench.bin":{"bytes":…}},"peakOpen":…}`.
pub fn parse_counts(line: &str) -> Result<Served, String> {
    let counts: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("bench server counts {line:?}: {error}"))?;
    let bytes = counts["sources"][PATH]["bytes"].as_u64();
    let peak_open = counts["peakOpen"].as_u64();
    bytes
        .zip(peak_open)
        .map(|(bytes, peak_open)| Served { bytes, peak_open })
        .ok_or_else(|| format!("bench server counts {line:?} name no bytes for {PATH} or no peakOpen"))
}

pub fn digest(binary: &Path, content: Content) -> Result<String, String> {
    let output = Command::new(binary)
        .arg("digest")
        .args(content.args())
        .output()
        .map_err(|error| format!("run {} digest: {error}", binary.display()))?;
    if !output.status.success() {
        return Err(format!("{} digest: {}", binary.display(), output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn next_line(stdout: &mut BufReader<ChildStdout>) -> Result<String, String> {
    let mut line = String::new();
    let read = stdout
        .read_line(&mut line)
        .map_err(|error| format!("read the bench server: {error}"))?;
    if read == 0 {
        return Err("the bench server ended early".into());
    }
    Ok(line.trim_end().to_owned())
}
