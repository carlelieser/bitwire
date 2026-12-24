//! The `fuzz` task: each fuzz target for a while, its new inputs kept
//! apart from the committed seeds.

use std::path::Path;
use std::process::Command;

use crate::{Failure, repo_root};

/// Runs libFuzzer through cargo-fuzz on nightly. New inputs go to
/// `target/fuzz-corpus/<target>`; `fuzz/seeds/<target>` is never written.
pub(crate) fn run_fuzz(args: &[String]) -> Result<(), Failure> {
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
