// A developer's tool: what it reports is for the terminal it runs in.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use xtask::bench::{self, Results};
use xtask::vendor::{self, Origin, Outcome};
use xtask::{
    bridge_symbols, bundled_binaries, feed, msi, own_paths, release_features, release_git, test_time, version,
};

mod fuzzing;

const USAGE: &str = "usage:
  cargo xtask check-layers [--manifest-path <path>]
  cargo xtask check-test-time
  cargo xtask check-release-features
  cargo xtask check-bundled-binaries
  cargo xtask check-bridge-symbols [<profile folder>]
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
        Some((task, [])) if task == "check-release-features" => run_check_release_features(),
        Some((task, [])) if task == "check-bundled-binaries" => run_check_bundled_binaries(),
        Some((task, rest)) if task == "check-bridge-symbols" => run_check_bridge_symbols(rest),
        Some((task, [])) if task == "check-version" => run_check_version(),
        Some((task, rest)) if task == "release-check" => run_release_check(rest),
        Some((task, [])) if task == "wix-config" => run_wix_config(),
        Some((task, rest)) if task == "bench" => run_bench(rest),
        Some((task, rest)) if task == "fuzz" => fuzzing::run_fuzz(rest),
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
    let root = manifest.parent().map_or_else(repo_root, Path::to_path_buf);
    let opened = own_paths::check(&root).map_err(|error| format!("check-layers: {error}"))?;
    for finding in &opened {
        eprintln!("check-layers: {finding}");
    }
    let count = violations.len() + opened.len();
    if count > 0 {
        return Err(format!("check-layers: {count} violation(s)").into());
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

/// Fails when a release build would turn on a QA-only feature (ADR-0014).
fn run_check_release_features() -> Result<(), Failure> {
    let findings = release_features::check(&repo_root(), release_features::QA_FEATURES);
    report("check-release-features", findings)
}

/// Fails when the release bundle leaves out a binary ARCHITECTURE §15 lists.
fn run_check_bundled_binaries() -> Result<(), Failure> {
    report("check-bundled-binaries", bundled_binaries::check(&repo_root()))
}

/// Prints each finding of a check and fails when there is one.
fn report<F: std::fmt::Display>(task: &str, found: Result<Vec<F>, String>) -> Result<(), Failure> {
    let findings = found.map_err(|error| format!("{task}: {error}"))?;
    for finding in &findings {
        eprintln!("{task}: {finding}");
    }
    if !findings.is_empty() {
        return Err(format!("{task}: {} finding(s)", findings.len()).into());
    }
    println!("{task}: ok");
    Ok(())
}

/// Checks a build of the torrent adapter, `target/release` unless given,
/// for the bridge's test-only symbols.
fn run_check_bridge_symbols(args: &[String]) -> Result<(), Failure> {
    let profile = match args {
        [] => repo_root().join("target/release"),
        [folder] => PathBuf::from(folder),
        _ => return Err(Failure::Usage),
    };
    let found = bridge_symbols::check(&profile).map_err(|error| format!("check-bridge-symbols: {error}"))?;
    for (file, symbols) in &found {
        eprintln!(
            "check-bridge-symbols: {} holds {}",
            file.display(),
            symbols.join(", ")
        );
    }
    if !found.is_empty() {
        return Err(format!(
            "check-bridge-symbols: {} file(s) hold test-only symbols",
            found.len()
        )
        .into());
    }
    println!("check-bridge-symbols: ok");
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
