//! `cargo xtask bench public`: SPEC §8 / P-81 download-speed check.
//! Downloads each host in a host-list file with both Bitwire and Chrome
//! (Playwright's `chrome` channel when Chrome is installed, otherwise
//! Playwright's bundled Chromium) and reports the median ratio.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::json;
use xtask::measure::binaries;
use xtask::measure::engine::Engine;
use xtask::measure::folder::RunFolder;
use xtask::measure::rpc::Rpc;

use crate::{Failure, repo_root};

const DEFAULT_ROUNDS: u32 = 3;
const DEFAULT_TARGET: f64 = 2.0;
const MIN_BYTES: u64 = 100_000_000;
const MAX_BYTES: u64 = 5_000_000_000;
const MIN_HOSTS: usize = 20;
const MIN_VALID_HOSTS: usize = 18;
const MIN_RATIO: f64 = 0.95;
const TRANSFER_LIMIT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_millis(100);
const HELPER: &str = include_str!("download.mjs");

struct Options {
    hosts_file: PathBuf,
    rounds: u32,
    target: f64,
    allow_few: bool,
}

struct BrowserInfo {
    kind: String,
    version: String,
}

pub(crate) fn run(args: &[String]) -> Result<(), Failure> {
    let options = parse_args(args)?;
    let urls = load_hosts(&options.hosts_file)?;
    if !options.allow_few && urls.len() < MIN_HOSTS {
        return Err(format!(
            "host list {} has {} host(s); the public benchmark needs at least {MIN_HOSTS} \
             (pass --allow-few to measure a smaller list)",
            options.hosts_file.display(),
            urls.len()
        )
        .into());
    }
    let root = repo_root();
    let target_dir = std::env::var_os("CARGO_TARGET_DIR");
    let engine = binaries::release_dir(&root, target_dir.as_deref()).join("bitwired");
    if let Some(warning) = binaries::check(&engine, &root)? {
        eprintln!("warning: {warning}");
    }
    let mut info = BrowserInfo {
        kind: String::new(),
        version: String::new(),
    };
    let mut seen: Vec<String> = Vec::new();
    let mut ratios: Vec<f64> = Vec::new();
    for url in &urls {
        match measure_host(&engine, url, &options, &mut info, &mut seen) {
            Ok(Some(ratio)) => ratios.push(ratio),
            Ok(None) => {}
            Err(error) => return Err(error.into()),
        }
    }
    if !options.allow_few && ratios.len() < MIN_VALID_HOSTS {
        return Err(format!(
            "only {} of {} hosts were valid; at least {MIN_VALID_HOSTS} are required",
            ratios.len(),
            urls.len()
        )
        .into());
    }
    if ratios.is_empty() {
        return Err(String::from("no valid hosts to measure").into());
    }
    let median = median(&mut ratios);
    let below = median < options.target;
    println!(
        "Public benchmark: median Chrome/Bitwire ratio {median:.3} (target >= {:.1})",
        options.target
    );
    if info.kind.is_empty() {
        println!("Browser: none measured");
    } else {
        println!("Browser: {} version {}", info.kind, info.version);
    }
    println!(
        "Host: {} {}, commit {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        git_describe()
    );
    if below {
        return Err(format!(
            "verdict: FAILED: median ratio {median:.3} is below the target {:.1}",
            options.target
        )
        .into());
    }
    println!("Verdict: PASS");
    Ok(())
}

fn parse_args(args: &[String]) -> Result<Options, Failure> {
    let mut options = Options {
        hosts_file: repo_root().join("bench/public-hosts.txt"),
        rounds: DEFAULT_ROUNDS,
        target: DEFAULT_TARGET,
        allow_few: false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--allow-few" => options.allow_few = true,
            "--rounds" => {
                options.rounds = rest
                    .next()
                    .and_then(|value| value.parse().ok())
                    .filter(|rounds| *rounds > 0)
                    .ok_or_else(|| Failure::Usage)?;
            }
            "--target" => {
                options.target = rest
                    .next()
                    .and_then(|value| value.parse().ok())
                    .filter(|target| *target > 0.0)
                    .ok_or_else(|| Failure::Usage)?;
            }
            _ if arg.starts_with("--") => return Err(Failure::Usage),
            _ => options.hosts_file = PathBuf::from(arg),
        }
    }
    Ok(options)
}

fn load_hosts(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("read host list {}: {error}", path.display()))?;
    let mut urls = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with("https://") || line.contains(char::is_whitespace) {
            return Err(format!(
                "{}:{} is not an https URL: {line:?}",
                path.display(),
                number + 1
            ));
        }
        if urls.contains(&line.to_string()) {
            return Err(format!("{} lists {line} twice", path.display()));
        }
        urls.push(line.to_owned());
    }
    if urls.is_empty() {
        return Err(format!("host list {} has no URLs", path.display()));
    }
    Ok(urls)
}

fn measure_host(
    engine: &Path,
    url: &str,
    options: &Options,
    info: &mut BrowserInfo,
    seen: &mut Vec<String>,
) -> Result<Option<f64>, String> {
    let size = probe_size(url)?;
    if size < MIN_BYTES || size > MAX_BYTES {
        eprintln!("excluded {url}: size {size} bytes is outside {MIN_BYTES}..={MAX_BYTES}");
        return Ok(None);
    }
    let mut chrome: Vec<u64> = Vec::new();
    let mut bitwire: Vec<u64> = Vec::new();
    let mut failures = String::new();
    for round in 0..options.rounds {
        if round % 2 == 0 {
            try_chrome(url, &mut chrome, &mut failures, info, seen)?;
            try_bitwire(engine, url, &mut bitwire, &mut failures)?;
        } else {
            try_bitwire(engine, url, &mut bitwire, &mut failures)?;
            try_chrome(url, &mut chrome, &mut failures, info, seen)?;
        }
    }
    let needed = usize::try_from(options.rounds.min(2)).unwrap_or(usize::MAX);
    if chrome.len() < needed || bitwire.len() < needed {
        eprintln!("excluded {url}: too few successful attempts ({failures})");
        return Ok(None);
    }
    let ratio = median_f64(&mut chrome.iter().map(|ms| *ms as f64).collect())
        / median_f64(&mut bitwire.iter().map(|ms| *ms as f64).collect());
    if ratio < MIN_RATIO {
        eprintln!("note: {url} ratio {ratio:.3} is below {MIN_RATIO}");
    }
    Ok(Some(ratio))
}

fn try_chrome(
    url: &str,
    times: &mut Vec<u64>,
    failures: &mut String,
    info: &mut BrowserInfo,
    seen: &mut Vec<String>,
) -> Result<(), String> {
    match chrome_download(url) {
        Ok(result) => {
            if !seen.contains(&result.kind) {
                seen.push(result.kind.clone());
            }
            if info.kind.is_empty() {
                info.kind = result.kind;
                info.version = result.version;
            } else if result.kind != info.kind {
                failures.push_str(&format!(" (browser changed to {})", result.kind));
            }
            times.push(result.ms);
            Ok(())
        }
        Err(error) => {
            failures.push_str(&format!("chrome failed: {error}; "));
            Ok(())
        }
    }
}

fn try_bitwire(engine: &Path, url: &str, times: &mut Vec<u64>, failures: &mut String) -> Result<(), String> {
    match bitwire_download(engine, url) {
        Ok(ms) => {
            times.push(ms);
            Ok(())
        }
        Err(error) => {
            failures.push_str(&format!("bitwire failed: {error}; "));
            Ok(())
        }
    }
}

struct ChromeResult {
    ms: u64,
    kind: String,
    version: String,
}

fn chrome_download(url: &str) -> Result<ChromeResult, String> {
    let folder =
        RunFolder::create(&std::env::temp_dir()).map_err(|error| format!("create a folder: {error}"))?;
    let script = folder.path().join("download.mjs");
    std::fs::write(&script, HELPER).map_err(|error| format!("write {}: {error}", script.display()))?;
    let mut command = Command::new("node");
    command
        .arg(&script)
        .arg(url)
        .arg(folder.path().join("download.bin"));
    if std::env::var_os("PLAYWRIGHT_PACKAGE").is_none() {
        if let Some(global_root) = npm_global_root() {
            command.env(
                "PLAYWRIGHT_PACKAGE",
                format!("{global_root}/playwright/index.mjs"),
            );
        }
    }
    let output = command.output().map_err(|error| format!("run node: {error}"))?;
    let _ = folder.close();
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let parsed: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| format!("bad download output: {error}"))?;
    let ms = parsed["ms"]
        .as_u64()
        .filter(|ms| *ms > 0)
        .ok_or("download reported no time")?;
    Ok(ChromeResult {
        ms,
        kind: parsed["kind"].as_str().unwrap_or("unknown").to_owned(),
        version: parsed["version"].as_str().unwrap_or("unknown").to_owned(),
    })
}

fn npm_global_root() -> Option<String> {
    let output = Command::new("npm").args(["root", "-g"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let root = String::from_utf8(output.stdout).ok()?;
    let root = root.trim();
    if root.is_empty() {
        None
    } else {
        Some(root.to_owned())
    }
}

fn bitwire_download(engine: &Path, url: &str) -> Result<u64, String> {
    let folder =
        RunFolder::create(&std::env::temp_dir()).map_err(|error| format!("create a folder: {error}"))?;
    let outcome = download_in_folder(engine, url, &folder);
    let _ = folder.close();
    outcome
}

fn download_in_folder(engine: &Path, url: &str, folder: &RunFolder) -> Result<u64, String> {
    let engine = Engine::start(engine, folder.path(), &[])?;
    let mut rpc = Rpc::connect(&engine.socket, &engine.token)?;
    let started = Instant::now();
    let id = rpc.add(json!({ "input": url }), json!({}))?;
    let deadline = started + TRANSFER_LIMIT;
    loop {
        let job = rpc.job(&id)?;
        match job.state.as_str() {
            "complete" => return Ok(started.elapsed().as_millis() as u64),
            "failed" | "paused" => {
                return Err(format!("job ended {}", job.state));
            }
            _ => {
                if Instant::now() >= deadline {
                    return Err("job did not complete within 10 minutes".to_owned());
                }
                std::thread::sleep(POLL);
            }
        }
    }
}

fn probe_size(url: &str) -> Result<u64, String> {
    let output = Command::new("curl")
        .args(["-sI", "-L", "--max-time", "15", url])
        .output()
        .map_err(|error| format!("run curl: {error}"))?;
    if !output.status.success() {
        return Err(format!("curl -I {url} failed: {}", output.status));
    }
    let headers = String::from_utf8_lossy(&output.stdout);
    let size = headers
        .lines()
        .rev()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<u64>().ok())
        })
        .ok_or_else(|| format!("no Content-Length for {url}"))?;
    Ok(size)
}

fn median(values: &mut Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        (values[middle - 1] + values[middle]) / 2.0
    }
}

fn median_f64(values: &mut Vec<f64>) -> f64 {
    median(values)
}

fn git_describe() -> String {
    Command::new("git")
        .args(["describe", "--always", "--dirty"])
        .current_dir(repo_root())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}
