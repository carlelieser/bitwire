// A developer's tool: what it reports is for the terminal it runs in.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use xtask::vendor::{self, Origin, Outcome};
use xtask::{
    Failure, bridge_symbols, bundled_binaries, feed, fuzz_lock, fuzzing, msi, npm_licenses, own_paths,
    release_features, release_git, repo_root, sbom, shell_lines, test_time, version,
};

mod benching;
mod scenarios;
#[cfg(unix)]
mod soak;

const USAGE: &str = "usage:
  cargo xtask check-layers [--manifest-path <path>]
  cargo xtask check-test-time
  cargo xtask check-release-features
  cargo xtask check-bundled-binaries
  cargo xtask check-fuzz-lock
  cargo xtask check-npm-licenses
  cargo xtask check-bridge-symbols [<profile folder>]
  cargo xtask check-version
  cargo xtask release-check [--tag <tag>]
  cargo xtask wix-config
  cargo xtask bench [--record <machine>] [--compare <machine>]
  cargo xtask bench <p1|p3|idle|p9>   (Unix only; see cargo xtask bench --help)
  cargo xtask fuzz [<target>] [--seconds <n>]
  cargo xtask sbom
  cargo xtask update-feed <packages> <output> [--url <base>] [--notes <file>]
  cargo xtask vendor-torrent [--from <folder>]
  cargo xtask soak <r2|r3|s1>   (Unix only; needs built bitwired and bw-bench-server)
  cargo xtask targets [--milestone <name>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((task, rest)) if task == "check-layers" => run_check_layers(rest),
        Some((task, [])) if task == "check-test-time" => run_check_test_time(),
        Some((task, [])) if task == "check-release-features" => run_check_release_features(),
        Some((task, [])) if task == "check-bundled-binaries" => run_check_bundled_binaries(),
        Some((task, [])) if task == "check-fuzz-lock" => run_check_fuzz_lock(),
        Some((task, [])) if task == "check-npm-licenses" => run_check_npm_licenses(),
        Some((task, rest)) if task == "check-bridge-symbols" => run_check_bridge_symbols(rest),
        Some((task, [])) if task == "check-version" => run_check_version(),
        Some((task, rest)) if task == "release-check" => run_release_check(rest),
        Some((task, [])) if task == "wix-config" => run_wix_config(),
        Some((task, rest)) if task == "bench" => benching::run_bench(rest),
        Some((task, rest)) if task == "fuzz" => fuzzing::run_fuzz(rest),
        Some((task, [])) if task == "sbom" => run_sbom(),
        Some((task, rest)) if task == "update-feed" => run_update_feed(rest),
        Some((task, rest)) if task == "vendor-torrent" => run_vendor_torrent(rest),
        #[cfg(unix)]
        Some((task, rest)) if task == "soak" => soak::run(rest),
        Some((task, rest)) if task == "targets" => run_targets(rest),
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

fn run_targets(args: &[String]) -> Result<(), Failure> {
    let milestone = match xtask::targets::parse_args(args) {
        Some(Some(milestone)) => milestone,
        Some(None) => "v0.1".to_owned(),
        None => return Err(Failure::Usage),
    };
    let rows = xtask::targets::collect();
    let path = xtask::targets::write(&repo_root(), &milestone, &rows)
        .map_err(|error| format!("targets: {error}"))?;
    println!("targets: wrote {}", path.display());
    Ok(())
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
    let written = shell_lines::check(&root).map_err(|error| format!("check-layers: {error}"))?;
    for direct in &written {
        eprintln!("check-layers: {direct}");
    }
    let count = violations.len() + opened.len() + written.len();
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

/// Fails when the fuzz lock holds a shared crate at a version the
/// workspace lock does not.
fn run_check_fuzz_lock() -> Result<(), Failure> {
    report("check-fuzz-lock", fuzz_lock::check(&repo_root()))
}

/// Fails when a bundled npm package has a licence outside the allowlist
/// in `npm-licenses.toml`. Regenerates `apps/ui/THIRD_PARTY_LICENSES`.
fn run_check_npm_licenses() -> Result<(), Failure> {
    report("check-npm-licenses", npm_licenses::check(&repo_root()))
}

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
        }
        _ => return Err(Failure::Usage),
    }
    // The release ships a SBOM per target: the gate fails when any
    // of the 24 files is missing or empty.
    run_sbom()?;
    println!("release-check: ok");
    Ok(())
}

fn run_sbom() -> Result<(), Failure> {
    let root = repo_root();
    let out = root.join("target/sbom");
    std::fs::create_dir_all(&out).map_err(|error| format!("sbom: create {}: {error}", out.display()))?;
    let mut kept = Vec::new();
    for triple in sbom::TARGETS {
        let made = sbom::run_target(&root, triple, &out).map_err(|error| format!("sbom: {error}"))?;
        kept.extend(made);
    }
    // What the tool leaves beside the manifests goes, not the SBOMs.
    let removed = sbom::tidy(&root, &kept).map_err(|error| format!("sbom: {error}"))?;
    for file in &removed {
        println!("sbom: removed {}", file.display());
    }
    let findings = sbom::check(&out);
    for finding in &findings {
        eprintln!("sbom: {finding}");
    }
    if !findings.is_empty() {
        return Err(format!("sbom: {} finding(s)", findings.len()).into());
    }
    println!("sbom: ok, {} file(s) in {}", kept.len(), out.display());
    Ok(())
}

/// For `--config`.
fn run_wix_config() -> Result<(), Failure> {
    println!("{}", msi::wix_config(env!("CARGO_PKG_VERSION"))?);
    Ok(())
}

fn run_update_feed(args: &[String]) -> Result<(), Failure> {
    let version = env!("CARGO_PKG_VERSION");
    let release = format!("{}/releases/download/v{version}", env!("CARGO_PKG_REPOSITORY"));
    let (packages, output, mut url, mut notes) = match args {
        [packages, output] => (packages, output, release, None),
        _ => return Err(Failure::Usage),
    };
    let mut rest = args.iter().skip(2).peekable();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(Failure::Usage)?;
        match flag.as_str() {
            "--url" => url = value.clone(),
            "--notes" => {
                notes = Some(std::fs::read_to_string(value).map_err(|error| format!("read {value}: {error}"))?);
            }
            _ => return Err(Failure::Usage),
        }
    }
    let signed =
        feed::signed_packages(Path::new(packages)).map_err(|error| format!("read {packages}: {error}"))?;
    let feed = feed::feed(version, &url, &signed, notes.as_deref()).map_err(|error| format!("update-feed: {error}"))?;
    let json = serde_json::to_string_pretty(&feed).expect("feeds serialize") + "\n";
    std::fs::create_dir_all(output).map_err(|error| format!("create {output}: {error}"))?;
    for channel in feed::channels(version) {
        let path = Path::new(output).join(format!("{channel}.json"));
        std::fs::write(&path, &json).map_err(|error| format!("write {}: {error}", path.display()))?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
