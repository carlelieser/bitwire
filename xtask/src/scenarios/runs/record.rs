//! A scenario's result lines: the conditions of the run, printed and
//! appended to `bench/results/v0.1.md`.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use xtask::measure::verdict::{self, Conditions, Outcome};

use super::TRANSFER;
use crate::Failure;

/// What a scenario measured, and what its rows say besides the figures.
pub(super) struct Measured {
    pub outcomes: Vec<Outcome>,
    /// The engine's own version, from its hello.
    pub engine: String,
    /// Facts of the run its rows carry, after the scenario's setup.
    pub notes: Vec<String>,
}

const IDLE: &str = "release engine, fresh data folder, default settings, no jobs; 60 s to settle, \
                    then 61 samples 1 s apart";

/// Prints each outcome's line and appends it to `bench/results/v0.1.md`;
/// fails when a criterion is missed.
pub(super) fn record(root: &Path, name: &str, measured: &Measured) -> Result<(), Failure> {
    let conditions = Conditions {
        commit: output(root, "git", &["describe", "--always", "--dirty", "--abbrev=9"])?,
        engine: format!("bitwired {}", measured.engine),
        date: output(root, "date", &["-u", "+%Y-%m-%d"])?,
        host: host(),
        setup: setup(name, &measured.notes),
    };
    let results = root.join("bench/results/v0.1.md");
    let mut file = OpenOptions::new()
        .append(true)
        .open(&results)
        .map_err(|error| format!("open {}: {error}", results.display()))?;
    for outcome in &measured.outcomes {
        let line = verdict::line(outcome, &conditions);
        println!("{line}");
        writeln!(file, "{line}").map_err(|error| format!("write {}: {error}", results.display()))?;
    }
    let missed: Vec<&str> = measured
        .outcomes
        .iter()
        .filter(|outcome| !outcome.is_met)
        .map(|outcome| outcome.criterion)
        .collect();
    if missed.is_empty() {
        return Ok(());
    }
    Err(format!("not met: {}", missed.join(", ")).into())
}

fn setup(name: &str, notes: &[String]) -> String {
    let mut setup = match name {
        "idle" => IDLE.to_owned(),
        "p3" => format!("{TRANSFER}; SHA-256 checksum given at the add"),
        "p9" => format!("{TRANSFER}; bytes written by the whole engine process"),
        _ => TRANSFER.to_owned(),
    };
    for note in notes {
        setup.push_str("; ");
        setup.push_str(note);
    }
    setup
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
