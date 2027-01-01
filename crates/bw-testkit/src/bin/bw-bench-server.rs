//! The benchmark server `cargo xtask bench` runs (bench/README.md).

// A tool whose output its caller reads.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use bw_runtime::TokioClock;
use bw_testkit::server::{BenchCert, FaultServer, Generated, Link, SourceCount};
use serde_json::json;

const PATH: &str = "/bench.bin";
const USAGE: &str = "usage: bw-bench-server serve --size <bytes> --seed <n> [--rate <bytes/s>] [--h2] \
       [--corrupt] [--always-429] [--drop-after <bytes>] [--tls expired|self-signed|wrong-name]
       bw-bench-server digest --size <bytes> --seed <n>";

#[derive(Default)]
struct Args {
    size: u64,
    seed: u64,
    rate: Option<u64>,
    offers_h2: bool,
    corrupt: bool,
    always_429: bool,
    drop_after: Option<u64>,
    cert: Option<BenchCert>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = args
        .split_first()
        .and_then(|(task, rest)| Some((task.as_str(), parse(rest)?)));
    match parsed {
        Some(("serve", args)) => serve(&args),
        Some(("digest", args)) => {
            println!("{}", content(&args).sha256());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn parse(flags: &[String]) -> Option<Args> {
    let mut args = Args::default();
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--h2" => args.offers_h2 = true,
            "--corrupt" => args.corrupt = true,
            "--always-429" => args.always_429 = true,
            "--tls" => {
                args.cert = Some(match flags.next()?.as_str() {
                    "expired" => BenchCert::Expired,
                    "self-signed" => BenchCert::SelfSigned,
                    "wrong-name" => BenchCert::WrongName,
                    _ => return None,
                });
            }
            "--size" | "--seed" | "--rate" | "--drop-after" => {
                let value: u64 = flags.next()?.parse().ok()?;
                match flag.as_str() {
                    "--size" => args.size = value,
                    "--seed" => args.seed = value,
                    "--rate" => args.rate = Some(value),
                    "--drop-after" => args.drop_after = Some(value),
                    _ => unreachable!(),
                }
            }
            _ => return None,
        }
    }
    Some(args)
}

fn content(args: &Args) -> Generated {
    Generated {
        seed: args.seed,
        len: args.size,
    }
}

fn serve(args: &Args) -> ExitCode {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the async runtime starts");
    runtime.block_on(async {
        let server = FaultServer::start_bench_cert(
            Arc::new(TokioClock),
            args.offers_h2,
            args.cert.unwrap_or(BenchCert::Normal),
        )
        .await;
        server.serve_generated(PATH, content(args));
        server.set_corrupt_generated(args.corrupt);
        server.set_drop_after(args.drop_after);
        server.set_always_429(args.always_429);
        server.shape_link(args.rate.map(|rate| Link::new(rate, rate / 100)));
        println!("{}", server.url(PATH));
        let stdin =
            tokio::task::spawn_blocking(|| std::io::copy(&mut std::io::stdin(), &mut std::io::sink()));
        let read = stdin.await;
        println!("{}", counts(&server.sources(), server.connections().peak_open));
        match read {
            Ok(Ok(_)) => ExitCode::SUCCESS,
            Ok(Err(error)) => {
                eprintln!("bw-bench-server: reading stdin failed: {error}");
                ExitCode::FAILURE
            }
            Err(error) => {
                eprintln!("bw-bench-server: the stdin reader failed: {error}");
                ExitCode::FAILURE
            }
        }
    })
}

fn counts(sources: &BTreeMap<String, SourceCount>, peak_open: u64) -> serde_json::Value {
    let by_path: serde_json::Map<String, serde_json::Value> = sources
        .iter()
        .map(|(path, count)| {
            let attempts: Vec<u128> = count
                .attempts
                .iter()
                .map(std::time::Duration::as_millis)
                .collect();
            (
                path.clone(),
                json!({ "bytes": count.bytes, "attemptsMs": attempts }),
            )
        })
        .collect();
    json!({ "sources": by_path, "peakOpen": peak_open })
}
