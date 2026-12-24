// A developer's tool: what it reports is for the terminal it runs in.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use xtask::bench::{self, Results};
use xtask::vendor::{self, Origin, Outcome};
use xtask::{feed, msi, release_git, test_time, version};

const USAGE: &str = "usage:
  cargo xtask check-layers [--manifest-path <path>]
  cargo xtask check-test-time
  cargo xtask check-version
  cargo xtask release-check [--tag <tag>]
  cargo xtask wix-config
  cargo xtask bench [--record <machine>] [--compare <machine>]
  cargo xtask fuzz [<target>] [--seconds <n>]
  cargo xtask update-feed <packages> <output> [--url <base>]
  cargo xtask vendor-torrent [--from <folder>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((task, rest)) if task == "check-layers" => run_check_layers(rest),
        Some((task, [])) if task == "check-test-time" => run_check_test_time(),
        Some((task, [])) if task == "check-version" => run_check_version(),
        Some((task, rest)) if task == "release-check" => run_release_check(rest),
        Some((task, [])) if task == "wix-config" => run_wix_config(),
        Some((task, rest)) if task == "bench" => run_bench(rest),
        Some((task, rest)) if task == "fuzz" => run_fuzz(rest),
        Some((task, rest)) if task == "update-feed" => run_update_feed(rest),
        Some((task, rest)) if task == "vendor-torrent" => run_vendor_torrent(rest),
        _ => Err(Failure::Usage),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Task(message)) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

enum Failure {
    Usage,
    Task(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Task(message)
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn run_check_layers(args: &[String]) -> Result<(), Failure> {
    let manifest = match args {
        [] => repo_root().join("Cargo.toml"),
        [flag, path] if flag == "--manifest-path" => PathBuf::from(path),
        _ => return Err(Failure::Usage),
    };
    let violations = xtask::check_layers(&manifest).map_err(|error| format!("check-layers: {error}"))?;
    for violation in &violations {
        eprintln!("check-layers: {violation}");
    }
    if !violations.is_empty() {
        return Err(format!("check-layers: {} violation(s)", violations.len()).into());
    }
    println!("check-layers: ok");
    Ok(())
}

fn run_check_test_time() -> Result<(), Failure> {
    let findings = test_time::check(&repo_root()).map_err(|error| format!("check-test-time: {error}"))?;
    for finding in &findings {
        eprintln!("check-test-time: {finding}");
    }
    if !findings.is_empty() {
        return Err(format!("check-test-time: {} finding(s)", findings.len()).into());
    }
    println!("check-test-time: ok");
    Ok(())
}

/// Unpacks the torrent adapter's pinned C++ sources into `.vendor/torrent`,
/// or `BITWIRE_TORRENT_VENDOR`, from their upstreams or from `--from`.
fn run_vendor_torrent(args: &[String]) -> Result<(), Failure> {
    let from = match args {
        [] => None,
        [flag, folder] if flag == "--from" => Some(PathBuf::from(folder)),
        _ => return Err(Failure::Usage),
    };
    let root = repo_root();
    let failed = |error: vendor::VendorError| format!("vendor-torrent: {error}");
    let sources = vendor::load(&root.join(vendor::SOURCES)).map_err(failed)?;
    let destination =
        std::env::var_os("BITWIRE_TORRENT_VENDOR").map_or_else(|| root.join(vendor::VENDOR), PathBuf::from);
    let origin = from.as_deref().map_or(Origin::Upstream, Origin::Folder);
    for source in &sources {
        let outcome = vendor::vendor(source, &destination, origin).map_err(failed)?;
        let done = match outcome {
            Outcome::Unpacked => "unpacked",
            Outcome::Current => "already unpacked",
        };
        println!("vendor-torrent: {} {} {done}", source.name, source.version);
    }
    Ok(())
}

fn run_check_version() -> Result<(), Failure> {
    version::check_version(env!("CARGO_PKG_VERSION"))?;
    println!("check-version: ok");
    Ok(())
}

/// Without `--tag`, prints the tag this version needs.
fn run_release_check(args: &[String]) -> Result<(), Failure> {
    let version = env!("CARGO_PKG_VERSION");
    match args {
        [] => println!("release-check: this version needs the tag v{version}"),
        [flag, tag] if flag == "--tag" => {
            let branches = release_git::release_branches_containing(&format!("refs/tags/{tag}"))?;
            version::release_check(tag, version, &branches)?;
            println!("release-check: ok");
        }
        _ => return Err(Failure::Usage),
    }
    Ok(())
}

/// Prints the Tauri config that sets the MSI's version, for `--config`.
fn run_wix_config() -> Result<(), Failure> {
    println!("{}", msi::wix_config(env!("CARGO_PKG_VERSION"))?);
    Ok(())
}

/// The cargo that invoked this task, so the pinned toolchain is used.
fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn run_bench(args: &[String]) -> Result<(), Failure> {
    let (record, compare) = match args {
        [] => (None, None),
        [flag, machine] if flag == "--record" => (Some(machine), None),
        [flag, machine] if flag == "--compare" => (None, Some(machine)),
        _ => return Err(Failure::Usage),
    };
    let root = repo_root();
    let output = cargo()
        .args(["bench", "--workspace", "--benches", "--locked"])
        .current_dir(&root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run benches: {error}"))?;
    if !output.status.success() {
        return Err(format!("benches failed: {}", output.status).into());
    }
    let results = bench::parse(&String::from_utf8_lossy(&output.stdout))?;
    print_results(&results);
    write_json(&root.join("target/bench/latest.json"), &results)?;
    if let Some(machine) = record {
        let path = baseline_path(&root, machine);
        write_json(&path, &results)?;
        println!("recorded baseline {}", path.display());
    }
    match compare {
        Some(machine) => gate(&root, machine, &results),
        None => Ok(()),
    }
}

fn baseline_path(root: &Path, machine: &str) -> PathBuf {
    root.join("bench/baselines").join(format!("{machine}.json"))
}

fn print_results(results: &Results) {
    for (name, metric) in results {
        println!("{name:32} {:>12.3} {}", metric.value, metric.unit);
    }
}

fn write_json(path: &Path, results: &Results) -> Result<(), Failure> {
    let parent = path.parent().expect("output paths have a folder");
    std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    let json = serde_json::to_string_pretty(results).expect("results serialize");
    std::fs::write(path, json + "\n").map_err(|error| format!("write {}: {error}", path.display()).into())
}

fn gate(root: &Path, machine: &str, results: &Results) -> Result<(), Failure> {
    let path = baseline_path(root, machine);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("read baseline {}: {error}", path.display()))?;
    let baseline: Results =
        serde_json::from_str(&text).map_err(|error| format!("parse baseline {}: {error}", path.display()))?;
    let verdicts = bench::compare(&baseline, results);
    for (name, verdict) in &verdicts {
        println!("{name:32} {verdict}");
    }
    let failures = verdicts.iter().filter(|(_, verdict)| verdict.fails()).count();
    if failures > 0 {
        return Err(format!(
            "{failures} metric(s) failed the {:.0}% gate against {machine}",
            bench::TOLERANCE * 100.0
        )
        .into());
    }
    Ok(())
}

/// Runs libFuzzer through cargo-fuzz on nightly. New inputs go to
/// `target/fuzz-corpus/<target>`; `fuzz/seeds/<target>` is never written.
fn run_fuzz(args: &[String]) -> Result<(), Failure> {
    let (target, seconds) = match args {
        [] => (None, 60),
        [target] => (Some(target.clone()), 60),
        [flag, seconds] if flag == "--seconds" => (None, parse_seconds(seconds)?),
        [target, flag, seconds] if flag == "--seconds" => (Some(target.clone()), parse_seconds(seconds)?),
        _ => return Err(Failure::Usage),
    };
    let root = repo_root();
    let targets = match target {
        Some(target) => vec![target],
        None => fuzz_targets(&root)?,
    };
    for target in targets {
        fuzz_one(&root, &target, seconds)?;
    }
    Ok(())
}

fn parse_seconds(text: &str) -> Result<u32, Failure> {
    text.parse().map_err(|_| Failure::Usage)
}

fn fuzz_targets(root: &Path) -> Result<Vec<String>, Failure> {
    let dir = root.join("fuzz/fuzz_targets");
    let entries = std::fs::read_dir(&dir).map_err(|error| format!("list {}: {error}", dir.display()))?;
    let mut targets: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            entry
                .path()
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .collect();
    targets.sort();
    Ok(targets)
}

fn fuzz_one(root: &Path, target: &str, seconds: u32) -> Result<(), Failure> {
    let corpus = root.join("target/fuzz-corpus").join(target);
    std::fs::create_dir_all(&corpus).map_err(|error| format!("create {}: {error}", corpus.display()))?;
    let seeds = root.join("fuzz/seeds").join(target);
    println!("fuzzing {target} for {seconds}s");
    // Name the host target: cargo-fuzz may otherwise pick one, such as musl,
    // that the address sanitizer can't build for.
    let status = Command::new("cargo")
        .args(["+nightly", "fuzz", "run", "--target", env!("XTASK_HOST"), target])
        .arg(&corpus)
        .arg(&seeds)
        .arg("--")
        .arg(format!("-max_total_time={seconds}"))
        .current_dir(root)
        .status()
        .map_err(|error| format!("could not run cargo-fuzz: {error}"))?;
    if !status.success() {
        return Err(format!("fuzz target {target} failed: {status}").into());
    }
    Ok(())
}

/// Writes the feed of each channel that offers this version, from the signed
/// packages in a folder.
fn run_update_feed(args: &[String]) -> Result<(), Failure> {
    let version = env!("CARGO_PKG_VERSION");
    let release = format!("{}/releases/download/v{version}", env!("CARGO_PKG_REPOSITORY"));
    let (packages, output, url) = match args {
        [packages, output] => (packages, output, &release),
        [packages, output, flag, url] if flag == "--url" => (packages, output, url),
        _ => return Err(Failure::Usage),
    };
    let signed =
        feed::signed_packages(Path::new(packages)).map_err(|error| format!("read {packages}: {error}"))?;
    let feed = feed::feed(version, url, &signed).map_err(|error| format!("update-feed: {error}"))?;
    let json = serde_json::to_string_pretty(&feed).expect("feeds serialize") + "\n";
    std::fs::create_dir_all(output).map_err(|error| format!("create {output}: {error}"))?;
    for channel in feed::channels(version) {
        let path = Path::new(output).join(format!("{channel}.json"));
        std::fs::write(&path, &json).map_err(|error| format!("write {}: {error}", path.display()))?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
