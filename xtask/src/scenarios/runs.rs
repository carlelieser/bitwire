//! Runs a scenario: starts the release engine (and the bench server for a
//! transfer), samples the engine each second, and records the verdicts.

mod record;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use xtask::measure::binaries;
use xtask::measure::engine::Engine;
use xtask::measure::folder::{self, RunFolder};
use xtask::measure::follow::{self, Clock, Progress, Wall};
use xtask::measure::rpc::{Job, Rpc};
use xtask::measure::server::{self, BenchServer, Content};
use xtask::measure::verdict::{self, Tick};
use xtask::measure::{TLS_SETTING, sampler};

use self::record::{Measured, record};
use crate::{Failure, repo_root};

const CONTENT: Content = Content {
    size: 10 << 30,
    seed: 335,
};
/// 1 Gbit/s, in bytes a second.
const LINK_RATE: u64 = 125_000_000;
const CONNECTIONS: u16 = 16;
const SETTLE: Duration = Duration::from_secs(60);
const IDLE_TICKS: u32 = 61;
/// 10 GiB at 1 Gbit/s takes about 90 s; a job that takes ten minutes is stuck.
const TRANSFER_LIMIT: Duration = Duration::from_secs(600);

const TRANSFER: &str = "release engine, fresh data folder; 10 GiB generated over TLS 1.3 and HTTP/1.1, \
                        16 connections, loopback link shaped to 1 Gbit/s of body bytes by a token bucket; \
                        sampled each second";

struct Binaries {
    engine: PathBuf,
    server: PathBuf,
}

pub(super) fn run(name: &str) -> Result<(), Failure> {
    let root = repo_root();
    let target = std::env::var_os("CARGO_TARGET_DIR");
    let release = binaries::release_dir(&root, target.as_deref());
    let mut notes = Vec::new();
    let engine = built(&root, release.join("bitwired"), &mut notes)?;
    // The temporary folder, not the checkout: a socket's path is short on Unix.
    let folder = RunFolder::create(&std::env::temp_dir())
        .map_err(|error| format!("create a run folder under the temporary folder: {error}"))?;
    let filesystem = sampler::filesystem(folder.path())
        .map_err(|error| format!("read the filesystem of {}: {error}", folder.path().display()))?;
    if name == "p9" {
        folder::refuse_for_p9(&filesystem)?;
    }
    notes.push(format!("run folder on {filesystem}"));
    let mut measured = if name == "idle" {
        idle(&engine, folder.path())?
    } else {
        let server = built(&root, release.join("bw-bench-server"), &mut notes)?;
        transfer(name, &Binaries { engine, server }, folder.path())?
    };
    folder
        .close()
        .map_err(|error| format!("remove the run folder: {error}"))?;
    notes.append(&mut measured.notes);
    measured.notes = notes;
    record(&root, name, &measured)
}

/// `binary` if it is built; a note on the rows if it is older than the source.
fn built(root: &Path, binary: PathBuf, notes: &mut Vec<String>) -> Result<PathBuf, String> {
    if let Some(warning) = binaries::check(&binary, root)? {
        eprintln!("warning: {warning}");
        notes.push(format!("STALE BINARY: {warning}"));
    }
    Ok(binary)
}

fn idle(engine: &Path, folder: &Path) -> Result<Measured, String> {
    let engine = Engine::start(engine, folder, &[TLS_SETTING])?;
    // A hello to read the engine's version, closed before the minute settles.
    let version = Rpc::connect(&engine.socket, &engine.token)?.engine;
    std::thread::sleep(SETTLE);
    let mut clock = Wall::start();
    let mut ticks = Vec::new();
    for count in 0..IDLE_TICKS {
        clock.wait_until(follow::POLL * count);
        ticks.push(tick(&engine, &clock, 0)?);
    }
    Ok(Measured {
        outcomes: verdict::idle(&ticks)?.to_vec(),
        engine: version,
        notes: Vec::new(),
    })
}

fn transfer(name: &str, binaries: &Binaries, folder: &Path) -> Result<Measured, String> {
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
    let mut live = Live {
        rpc: &mut rpc,
        engine: &engine,
        id: &id,
    };
    let ticks = follow::follow(&mut live, &mut Wall::start(), TRANSFER_LIMIT)?;
    let served = bench.finish()?;
    let outcome = match name {
        "p1" => verdict::throughput(&ticks),
        "p3" => verdict::transfer_cpu(&ticks),
        _ => {
            let after = usage(&engine)?;
            verdict::amplification(after.written.saturating_sub(before.written), served.bytes)
        }
    }?;
    Ok(Measured {
        outcomes: vec![outcome],
        engine: rpc.engine,
        notes: vec![format!("server peak {} open connections", served.peak_open)],
    })
}

/// The job and the engine process, as [`follow::follow`] polls them.
struct Live<'a> {
    rpc: &'a mut Rpc,
    engine: &'a Engine,
    id: &'a str,
}

impl Progress for Live<'_> {
    fn poll(&mut self) -> Result<(Job, sampler::Usage), String> {
        let job = self.rpc.job(self.id)?;
        Ok((job, usage(self.engine)?))
    }
}

fn tick(engine: &Engine, clock: &Wall, completed: u64) -> Result<Tick, String> {
    Ok(Tick {
        at: clock.elapsed(),
        completed,
        usage: usage(engine)?,
    })
}

fn usage(engine: &Engine) -> Result<sampler::Usage, String> {
    sampler::read(engine.pid()).map_err(|error| format!("sample the engine ({}): {error}", engine.pid()))
}
