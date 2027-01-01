//! `cargo xtask targets`: reports the A-145 stand-ins for NFR-C1 on this
//! host and writes the table to `bench/results/targets-<milestone>.md`.
//! The default milestone is `v0.1`; pass `--milestone <name>` to use another.

use std::path::Path;
use std::process::Command;

const ROSETTA_DYLIB: &str = "/usr/libexec/oah/lib/libRosettaRuntime.dylib";
const CROSS_LINT_TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail(String),
    NotRun(String),
}

impl Outcome {
    fn label(&self) -> String {
        match self {
            Self::Pass => "pass".to_owned(),
            Self::Fail(detail) => format!("fail: {detail}"),
            Self::NotRun(reason) => format!("not run: {reason}"),
        }
    }
}

pub struct Row {
    pub stand_in: &'static str,
    pub target: &'static str,
    pub what_ran: String,
    pub result: Outcome,
}

pub fn parse_args(args: &[String]) -> Option<Option<String>> {
    match args {
        [] => Some(None),
        [flag, value] if flag == "--milestone" => Some(Some(value.clone())),
        _ => None,
    }
}

fn run(command: &str, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(command)
        .args(args)
        .output()
        .map_err(|error| format!("run {command}: {error}"))
}

fn status_result(output: &std::process::Output, what: &str) -> Outcome {
    if output.status.success() {
        Outcome::Pass
    } else {
        Outcome::Fail(format!("{what} exited with {}", output.status))
    }
}

fn host_is_macos_arm64() -> bool {
    let Ok(system) = run("uname", &["-s"]) else {
        return false;
    };
    let Ok(machine) = run("uname", &["-m"]) else {
        return false;
    };
    system.stdout == b"Darwin\n" && machine.stdout == b"arm64\n"
}

fn check_native() -> Row {
    if !host_is_macos_arm64() {
        return Row {
            stand_in: "macOS arm64",
            target: "aarch64-apple-darwin",
            what_ran: "host check (uname -s / uname -m)".to_owned(),
            result: Outcome::NotRun("host is not macOS arm64".to_owned()),
        };
    }
    let result = match run("cargo", &["check", "--locked", "--all-targets"]) {
        Ok(output) => status_result(&output, "cargo check --all-targets"),
        Err(error) => Outcome::Fail(error),
    };
    Row {
        stand_in: "macOS arm64",
        target: "aarch64-apple-darwin",
        what_ran: "cargo check --locked --all-targets (native)".to_owned(),
        result,
    }
}

fn check_rosetta() -> Row {
    let what_ran = "arch -x86_64 /usr/bin/true (Rosetta x86_64 execution)".to_owned();
    if !Path::new(ROSETTA_DYLIB).exists() {
        return Row {
            stand_in: "macOS x64",
            target: "x86_64-apple-darwin",
            what_ran,
            result: Outcome::NotRun(format!("{ROSETTA_DYLIB} is missing")),
        };
    }
    let result = match run("arch", &["-x86_64", "/usr/bin/true"]) {
        Ok(output) => status_result(&output, "arch -x86_64 /usr/bin/true"),
        Err(error) => Outcome::Fail(error),
    };
    Row {
        stand_in: "macOS x64",
        target: "x86_64-apple-darwin",
        what_ran,
        result,
    }
}

fn check_guest() -> Row {
    let what_ran = "qemu-system-aarch64 presence (Linux arm64 guest)".to_owned();
    let result = match run("qemu-system-aarch64", &["--version"]) {
        Ok(output) if output.status.success() => Outcome::Pass,
        Ok(output) => Outcome::Fail(format!("qemu-system-aarch64 exited with {output:?}")),
        Err(_) => Outcome::NotRun("qemu-system-aarch64 not found".to_owned()),
    };
    Row {
        stand_in: "Linux arm64",
        target: "aarch64-unknown-linux-gnu",
        what_ran,
        result,
    }
}

fn check_cross_lint(triple: &'static str) -> Row {
    let what_ran = format!("cargo clippy --locked --target {triple} --all-targets -- -D warnings");
    let result = match run(
        "cargo",
        &[
            "clippy",
            "--locked",
            "--target",
            triple,
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    ) {
        Ok(output) => status_result(&output, &what_ran),
        Err(error) => Outcome::Fail(error),
    };
    Row {
        stand_in: "cross-lint",
        target: triple,
        what_ran,
        result,
    }
}

pub fn collect() -> Vec<Row> {
    let mut rows = vec![check_native(), check_rosetta(), check_guest()];
    for triple in CROSS_LINT_TARGETS {
        rows.push(check_cross_lint(triple));
    }
    rows
}

pub fn render(milestone: &str, rows: &[Row]) -> String {
    let mut out = format!(
        "# NFR-C1 target stand-ins for {milestone}\n\n\
         Recorded by `cargo xtask targets`. Each row is one A-145 stand-in\n\
         check attempted on the recording host; the cross-lint rows cover\n\
         the remaining NFR-C1 targets.\n\n\
         | Stand-in | Target | What ran | Result |\n\
         | -------- | ------ | -------- | ------ |\n"
    );
    for row in rows {
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            row.stand_in,
            row.target,
            row.what_ran,
            row.result.label()
        ));
    }
    out
}

pub fn write(root: &Path, milestone: &str, rows: &[Row]) -> Result<std::path::PathBuf, String> {
    let path = root.join(format!("bench/results/targets-{milestone}.md"));
    std::fs::create_dir_all(path.parent().expect("bench/results"))
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    std::fs::write(&path, render(milestone, rows))
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_defaults_and_rejects_extras() {
        assert_eq!(parse_args(&[]), Some(None));
        assert_eq!(
            parse_args(&["--milestone".to_owned(), "v0.2".to_owned()]),
            Some(Some("v0.2".to_owned()))
        );
        assert_eq!(parse_args(&["v0.2".to_owned()]), None);
        assert_eq!(parse_args(&["--milestone".to_owned()]), None);
    }

    #[test]
    fn render_includes_every_row() {
        let rows = vec![Row {
            stand_in: "macOS arm64",
            target: "aarch64-apple-darwin",
            what_ran: "cargo check --locked --all-targets (native)".to_owned(),
            result: Outcome::Pass,
        }];
        let rendered = render("v0.1", &rows);
        assert!(rendered.contains("| macOS arm64 | aarch64-apple-darwin |"));
        assert!(rendered.contains("| pass |"));
    }
}
