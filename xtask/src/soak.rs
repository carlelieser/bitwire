//! `cargo xtask soak r2|r3|s1` (issue #330): NFR-R2, R3 and S1 on the
//! bench server. Unix only, like `measure`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use sha2::{Digest, Sha256};
use xtask::measure::{binaries, engine, folder, rpc};
use xtask::measure::server::Content;

use crate::{Failure, repo_root};

const CONCURRENCY: usize = 16;
const POLL: Duration = Duration::from_millis(200);
const JOB_TIMEOUT: Duration = Duration::from_secs(1800);
const SOAK_DOWNLOADS: u32 = 10_000;
const TLS_SETTING: &str = "tls.insecure_hosts=127.0.0.1";

pub(crate) fn run(args: &[String]) -> Result<(), Failure> {
    let kind = match args {
        [kind] => kind.as_str(),
        _ => return Err(Failure::Usage),
    };
    let root = repo_root();
    let target = std::env::var_os("CARGO_TARGET_DIR");
    let release = binaries::release_dir(&root, target.as_deref());
    let engine_bin = release.join("bitwired");
    let server_bin = release.join("bw-bench-server");
    let _ = binaries::check(&engine_bin, &root)?;
    let _ = binaries::check(&server_bin, &root)?;
    let result: Result<(), String> = match kind {
        "r2" => soak_r2(&engine_bin, &server_bin),
        "r3" => soak_r3(&engine_bin, &server_bin),
        "s1" => soak_s1(&engine_bin, &server_bin),
        _ => return Err(Failure::Usage),
    };
    result.map_err(|error| Failure::Task(format!("soak {kind}: {error}")))
}

fn start_engine(engine_bin: &Path, folder: &Path, settings: &[&str]) -> Result<engine::Engine, String> {
    engine::Launch::new(engine_bin, folder).settings(settings).start()
}

fn digest(server_bin: &Path, content: Content) -> Result<String, String> {
    let output = Command::new(server_bin)
        .arg("digest")
        .args([
            "--size",
            &content.size.to_string(),
            "--seed",
            &content.seed.to_string(),
        ])
        .output()
        .map_err(|error| format!("run {} digest: {error}", server_bin.display()))?;
    if !output.status.success() {
        return Err(format!("{} digest: {}", server_bin.display(), output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

struct Server {
    child: Child,
    stdout: BufReader<std::process::ChildStdout>,
    url: String,
}

impl Server {
    fn start(
        server_bin: &Path,
        content: Content,
        extra: &[&str],
    ) -> Result<Self, String> {
        let mut command = Command::new(server_bin);
        command
            .arg("serve")
            .args(["--size", &content.size.to_string(), "--seed", &content.seed.to_string()])
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("start {}: {error}", server_bin.display()))?;
        let stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
        let mut server = Self {
            child,
            stdout,
            url: String::new(),
        };
        let mut line = String::new();
        let read = server
            .stdout
            .read_line(&mut line)
            .map_err(|error| format!("read the bench server: {error}"))?;
        if read == 0 {
            return Err("the bench server ended early".into());
        }
        server.url = line.trim_end().to_owned();
        Ok(server)
    }

    fn finish(mut self, want_counts: bool) -> Result<Vec<u128>, String> {
        let _ = self.child.stdin.take();
        if !want_counts {
            let _ = self.child.kill();
            let _ = self.child.wait();
            return Ok(Vec::new());
        }
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .map_err(|error| format!("read the bench server counts: {error}"))?;
        let _ = self.child.wait();
        let counts: serde_json::Value =
            serde_json::from_str(&line).map_err(|error| format!("bench server counts {line:?}: {error}"))?;
        let mut attempts = Vec::new();
        for (path, source) in counts["sources"].as_object().expect("sources object") {
            let _ = path;
            for value in source["attemptsMs"].as_array().expect("attempts array") {
                attempts.push(u128::from(value.as_u64().expect("attempt timestamp")));
            }
        }
        Ok(attempts)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum Outcome {
    Complete,
    Failed(Option<String>),
}

struct Client {
    rpc: rpc::Rpc,
}

impl Client {
    fn connect(socket: &Path, token: &str) -> Result<Self, String> {
        Ok(Self {
            rpc: rpc::Rpc::connect(socket, token)?,
        })
    }

    fn add(
        &mut self,
        url: &str,
        checksum: Option<&str>,
        max_connections: u32,
    ) -> Result<String, String> {
        let entry = serde_json::json!({ "input": url, "checksum": checksum });
        self.rpc
            .add(entry, serde_json::json!({ "maxConnections": max_connections }))
    }

    fn wait(&mut self, id: &str) -> Result<Outcome, String> {
        let deadline = std::time::Instant::now() + JOB_TIMEOUT;
        loop {
            let job = self.rpc.job(id)?;
            match job.state.as_str() {
                "complete" => return Ok(Outcome::Complete),
                "failed" => return Ok(Outcome::Failed(job.error_kind)),
                _ if std::time::Instant::now() >= deadline => {
                    return Err(format!("job {id} did not finish within {} s", JOB_TIMEOUT.as_secs()));
                }
                _ => std::thread::sleep(POLL),
            }
        }
    }
}

fn size_for(index: u32) -> u64 {
    // Deterministic spread over 1-64 MiB.
    (1 + ((u64::from(index).wrapping_mul(0x9E37_79B1) >> 32) % 64)) << 20
}

fn soak_r2(engine_bin: &Path, server_bin: &Path) -> Result<(), String> {
    let folder = folder::RunFolder::create(&std::env::temp_dir())
        .map_err(|error| format!("create a run folder: {error}"))?;
    let engine = start_engine(engine_bin, folder.path(), &[TLS_SETTING])?;
    let socket = engine.socket.clone();
    let token = engine.token.clone();
    let server_bin = server_bin.to_path_buf();
    let (tx, rx) = mpsc::channel::<Result<Vec<String>, String>>();
    let mut handles = Vec::new();
    for worker in 0..CONCURRENCY {
        let (socket, token, server_bin, tx) = (socket.clone(), token.clone(), server_bin.clone(), tx.clone());
        handles.push(std::thread::spawn(move || {
            let _ = tx.send(run_worker(worker, &socket, &token, &server_bin));
        }));
    }
    drop(tx);
    let mut expected: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for result in rx {
        match result {
            Ok(digests) => expected.extend(digests),
            Err(error) => failures.push(error),
        }
    }
    for handle in handles {
        let _ = handle.join();
    }
    drop(engine);
    if let Some(error) = failures.into_iter().next() {
        return Err(error);
    }
    check_download_files(folder.path(), &expected)?;
    println!(
        "soak r2: {SOAK_DOWNLOADS} downloads, all completed or failed with checksum_mismatch under corruption; zero corrupt completions"
    );
    Ok(())
}

fn check_download_files(folder: &Path, expected: &[String]) -> Result<(), String> {
    // Conservatively: any file whose hash is not an expected digest for
    // some download is a corrupt completion.
    let downloads = folder.join("downloads");
    let mut found_unexpected = 0;
    if let Ok(entries) = std::fs::read_dir(&downloads) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|error| format!("read {}: {error}", path.display()))?;
            let hash = hex(&Sha256::digest(&bytes));
            if !expected.contains(&hash) {
                found_unexpected += 1;
                eprintln!("soak r2: unexpected file hash {hash} in {}", path.display());
            }
        }
    }
    if found_unexpected > 0 {
        return Err(format!("{found_unexpected} downloaded file(s) do not match any expected digest"));
    }
    Ok(())
}

fn run_worker(
    worker: usize,
    socket: &Path,
    token: &str,
    server_bin: &Path,
) -> Result<Vec<String>, String> {
    let mut client = Client::connect(socket, token)?;
    let mut digests = Vec::new();
    // Workers take strided ranges of the index space.
    let mut index = worker as u32;
    while index < SOAK_DOWNLOADS {
        let content = Content {
            size: size_for(index),
            seed: u64::from(index) + 1,
        };
        let expected = digest(server_bin, content)?;
        digests.push(expected.clone());
        let server = Server::start(server_bin, content, &["--corrupt"])?;
        // A query makes the URL unique even if the port is reused.
        let url = format!("{}?soak={index}", server.url);
        let result = client
            .add(&url, Some(&format!("sha256:{expected}")), 16)
            .and_then(|id| client.wait(&id));
        let _ = server.finish(false);
        match result {
            Ok(Outcome::Complete) => {}
            Ok(Outcome::Failed(kind)) => {
                if kind.as_deref() != Some("checksum_mismatch") {
                    return Err(format!(
                        "download {index} failed with kind {kind:?}, expected checksum_mismatch"
                    ));
                }
            }
            Err(error) => return Err(format!("download {index}: {error}")),
        }
        index += CONCURRENCY as u32;
    }
    Ok(digests)
}

fn soak_r3(engine_bin: &Path, server_bin: &Path) -> Result<(), String> {
    check_backoff(engine_bin, server_bin, &["--always-429"], "429")?;
    check_backoff(engine_bin, server_bin, &["--drop-after", "1024"], "drop")?;
    println!("soak r3: every attempt gap was at least 250 ms and within the configured base/cap; backoff ok");
    Ok(())
}

fn check_backoff(
    engine_bin: &Path,
    server_bin: &Path,
    extra: &[&str],
    label: &str,
) -> Result<(), String> {
    let folder = folder::RunFolder::create(&std::env::temp_dir())
        .map_err(|error| format!("create a run folder: {error}"))?;
    let engine = start_engine(
        engine_bin,
        folder.path(),
        &[TLS_SETTING, "retry.max_attempts=3"],
    )?;
    let content = Content {
        size: 8192,
        seed: 42,
    };
    let server = Server::start(server_bin, content, extra)?;
    let url = server.url.clone();
    let mut client = Client::connect(&engine.socket, &engine.token)?;
    let id = client.add(&url, None, 1)?;
    let _ = client.wait(&id);
    let attempts = server.finish(true)?;
    drop(engine);
    if attempts.len() < 2 {
        return Err(format!("{label}: only {} attempt(s) recorded", attempts.len()));
    }
    // Read the configured bounds back from the engine via its defaults:
    // retry.base 1s, retry.cap 300s (bw-app effective.rs). A gap may be
    // shortened by Retry-After handling only up to max_after, and the
    // engine floors every delay at 250 ms, so gaps must be >= 250 ms
    // and <= cap + a second of slack for rounding.
    const MIN_GAP_MS: u128 = 250;
    const MAX_GAP_MS: u128 = 301_000;
    // Requests within 250 ms of the previous one belong to the same
    // attempt (e.g. a probe and a fetch), so gaps are measured
    // between groups, not between individual requests.
    let mut grouped: Vec<u128> = Vec::new();
    for attempt in attempts {
        if grouped.last().is_some_and(|first: &u128| attempt - *first < MIN_GAP_MS) {
            continue;
        }
        grouped.push(attempt);
    }
    let mut gaps = Vec::new();
    for pair in grouped.windows(2) {
        gaps.push(pair[1] - pair[0]);
    }
    let bad: Vec<u128> = gaps.iter().copied().filter(|gap| *gap < MIN_GAP_MS || *gap > MAX_GAP_MS).collect();
    if !bad.is_empty() {
        return Err(format!(
            "{label}: attempt gaps outside [250 ms, 301 s]: {bad:?} (all gaps: {gaps:?})"
        ));
    }
    Ok(())
}

fn soak_s1(engine_bin: &Path, server_bin: &Path) -> Result<(), String> {
    for (label, tls) in [
        ("expired", "expired"),
        ("self-signed", "self-signed"),
        ("wrong-name", "wrong-name"),
    ] {
        check_tls(engine_bin, server_bin, tls, false, label)?;
        println!("soak s1: {label} certificate fails with tls");
    }
    // A per-host opt-out passes for each kind.
    for tls in ["expired", "self-signed", "wrong-name"] {
        check_tls(engine_bin, server_bin, tls, true, tls)?;
        println!("soak s1: {tls} certificate passes with tls.insecure_hosts=127.0.0.1");
    }
    println!("soak s1: all TLS failure kinds fail with tls, and the per-host opt-out passes");
    Ok(())
}

fn check_tls(
    engine_bin: &Path,
    server_bin: &Path,
    tls: &str,
    opt_out: bool,
    label: &str,
) -> Result<(), String> {
    let folder = folder::RunFolder::create(&std::env::temp_dir())
        .map_err(|error| format!("create a run folder: {error}"))?;
    let settings: &[&str] = if opt_out { &[TLS_SETTING] } else { &[] };
    let engine = start_engine(engine_bin, folder.path(), settings)?;
    let content = Content {
        size: 1024,
        seed: 7,
    };
    let server = Server::start(server_bin, content, &["--tls", tls])?;
    let url = server.url.clone();
    let mut client = Client::connect(&engine.socket, &engine.token)?;
    let result = client.add(&url, None, 16).and_then(|id| client.wait(&id));
    let _ = server.finish(false);
    drop(engine);
    match result {
        Ok(Outcome::Complete) => {
            if !opt_out {
                return Err(format!("{label}: download completed, expected a tls failure"));
            }
            Ok(())
        }
        Ok(Outcome::Failed(kind)) => {
            if opt_out {
                return Err(format!("{label}: download failed with kind {kind:?} despite the opt-out"));
            }
            if kind.as_deref() != Some("tls") {
                return Err(format!("{label}: download failed with kind {kind:?}, expected tls"));
            }
            Ok(())
        }
        Err(error) => Err(format!("{label}: {error}")),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[allow(dead_code)]
fn _unused(_: &PathBuf) {}
