//! Runs a scenario: starts the release engine (and the bench server for a
//! transfer), samples the engine each second, and records the verdicts.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::json;
use xtask::measure::engine::Engine;
use xtask::measure::rpc::Rpc;
use xtask::measure::server::{self, BenchServer, Content};
use xtask::measure::verdict::{self, Conditions, Outcome, Tick};
use xtask::measure::{TLS_SETTING, sampler};

use crate::{Failure, repo_root};

const CONTENT: Content = Content {
    size: 10 << 30,
    seed: 335,
};
/// 1 Gbit/s, in bytes a second.
const LINK_RATE: u64 = 125_000_000;
const CONNECTIONS: u16 = 16;
const POLL: Duration = Duration::from_secs(1);
const SETTLE: Duration = Duration::from_secs(60);
const IDLE_TICKS: u32 = 61;

const TRANSFER: &str = "release engine, fresh data folder; 10 GiB generated over TLS 1.3 and HTTP/1.1, \
                        16 connections, loopback shaped to 1 Gbit/s by a token bucket; sampled each second";
const IDLE: &str = "release engine, fresh data folder, default settings, no jobs; 60 s to settle, \
                    then 61 samples 1 s apart";

struct Binaries {
    engine: PathBuf,
    server: PathBuf,
}

pub(super) fn run(name: &str) -> Result<(), Failure> {
    let root = repo_root();
    let release = root.join("target/release");
    let engine = built(release.join("bitwired"))?;
    // The temporary folder, not the checkout: a socket's path is short on Unix.
    let folder = std::env::temp_dir().join(format!("bitwire-bench-{name}"));
    fresh(&folder)?;
    let outcomes = if name == "idle" {
        idle(&engine, &folder)?.to_vec()
    } else {
        let server = built(release.join("bw-bench-server"))?;
        vec![transfer(name, &Binaries { engine, server }, &folder)?]
    };
    std::fs::remove_dir_all(&folder).map_err(|error| format!("remove {}: {error}", folder.display()))?;
    record(&root, name, &outcomes)
}

fn built(binary: PathBuf) -> Result<PathBuf, String> {
    if binary.exists() {
        return Ok(binary);
    }
    Err(format!(
        "{} is not built; see cargo xtask bench --help",
        binary.display()
    ))
}

fn fresh(folder: &Path) -> Result<(), String> {
    if folder.exists() {
        std::fs::remove_dir_all(folder).map_err(|error| format!("remove {}: {error}", folder.display()))?;
    }
    std::fs::create_dir_all(folder).map_err(|error| format!("create {}: {error}", folder.display()))
}

fn idle(engine: &Path, folder: &Path) -> Result<[Outcome; 2], String> {
    let engine = Engine::start(engine, folder, &[TLS_SETTING])?;
    std::thread::sleep(SETTLE);
    let started = Instant::now();
    let mut ticks = Vec::new();
    for count in 0..IDLE_TICKS {
        wait_until(started + POLL * count);
        ticks.push(tick(&engine, started, 0)?);
    }
    verdict::idle(&ticks)
}

fn transfer(name: &str, binaries: &Binaries, folder: &Path) -> Result<Outcome, String> {
    let checksum = match name {
        "p3" => Some(format!("sha256:{}", server::digest(&binaries.server, CONTENT)?)),
        _ => None,
    };
    let bench = BenchServer::start(&binaries.server, CONTENT, LINK_RATE)?;
    let engine = Engine::start(&binaries.engine, folder, &[TLS_SETTING])?;
    let mut rpc = Rpc::connect(&engine.socket, &engine.token)?;
    let before = usage(&engine)?;
    let entry = json!({ "input": bench.url, "checksum": checksum });
    let id = rpc.add(entry, json!({ "maxConnections": CONNECTIONS }))?;
    let ticks = follow(&mut rpc, &engine, &id)?;
    let sent = bench.finish()?;
    match name {
        "p1" => verdict::throughput(&ticks),
        "p3" => verdict::transfer_cpu(&ticks),
        _ => {
            let after = usage(&engine)?;
            verdict::amplification(after.written - before.written, sent)
        }
    }
}

/// A tick each second from the add until the job completes.
fn follow(rpc: &mut Rpc, engine: &Engine, id: &str) -> Result<Vec<Tick>, String> {
    let started = Instant::now();
    let mut ticks = Vec::new();
    loop {
        let job = rpc.job(id)?;
        ticks.push(tick(engine, started, job.completed_bytes)?);
        match job.state.as_str() {
            "complete" => return Ok(ticks),
            "failed" | "paused" => return Err(format!("the job ended {}", job.state)),
            _ => wait_until(started + POLL * u32::try_from(ticks.len()).unwrap_or(u32::MAX)),
        }
    }
}

fn tick(engine: &Engine, started: Instant, completed: u64) -> Result<Tick, String> {
    Ok(Tick {
        at: started.elapsed(),
        completed,
        usage: usage(engine)?,
    })
}

fn usage(engine: &Engine) -> Result<sampler::Usage, String> {
    sampler::read(engine.pid()).map_err(|error| format!("sample the engine ({}): {error}", engine.pid()))
}

fn wait_until(due: Instant) {
    std::thread::sleep(due.saturating_duration_since(Instant::now()));
}

/// Prints each outcome's line and appends it to `bench/results/v0.1.md`;
/// fails when a criterion is missed.
fn record(root: &Path, name: &str, outcomes: &[Outcome]) -> Result<(), Failure> {
    let conditions = Conditions {
        commit: output(root, "git", &["rev-parse", "--short=9", "HEAD"])?,
        date: output(root, "date", &["-u", "+%Y-%m-%d"])?,
        host: host(),
        setup: setup(name),
    };
    let results = root.join("bench/results/v0.1.md");
    let mut file = OpenOptions::new()
        .append(true)
        .open(&results)
        .map_err(|error| format!("open {}: {error}", results.display()))?;
    for outcome in outcomes {
        let line = verdict::line(outcome, &conditions);
        println!("{line}");
        writeln!(file, "{line}").map_err(|error| format!("write {}: {error}", results.display()))?;
    }
    let missed: Vec<&str> = outcomes
        .iter()
        .filter(|outcome| !outcome.is_met)
        .map(|outcome| outcome.criterion)
        .collect();
    if missed.is_empty() {
        return Ok(());
    }
    Err(format!("missed {}", missed.join(", ")).into())
}

fn setup(name: &str) -> String {
    match name {
        "idle" => IDLE.to_owned(),
        "p3" => format!("{TRANSFER}; SHA-256 checksum given at the add"),
        "p9" => format!("{TRANSFER}; bytes written by the whole engine process"),
        _ => TRANSFER.to_owned(),
    }
}

fn host() -> String {
    let cpus = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    format!("{} {}, {cpus} CPUs", std::env::consts::OS, std::env::consts::ARCH)
}

fn output(root: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("run {program}: {error}"))?;
    if !output.status.success() {
        return Err(format!("{program} {}: {}", args.join(" "), output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
