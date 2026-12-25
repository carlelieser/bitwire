//! The `bench` task: the workspace's benches, their results kept, and a
//! machine's baseline recorded or compared against.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use xtask::bench::{self, Results};

use crate::{Failure, repo_root, scenarios};

/// The cargo that invoked this task, so the pinned toolchain is used.
fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Runs the workspace's benches, writes their results, and records them as
/// a machine's baseline or compares them with one.
pub(crate) fn run_bench(args: &[String]) -> Result<(), Failure> {
    let (record, compare) = match args {
        [flag] if flag == "--help" => {
            println!("{}", scenarios::HELP);
            return Ok(());
        }
        [scenario] if scenarios::is_scenario(scenario) => return scenarios::run(scenario),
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
