//! Bitwire engine daemon.
//!
//! `bitwired [--data-dir <path>] [--config-dir <path>] [--download-dir <path>] [--set <key>=<value>]...`
//! starts the engine, prints where it listens, and runs until interrupted
//! or terminated. Its folders are `--data-dir`, else as ARCHITECTURE §8.2
//! has them (`BITWIRE_DATA_DIR`, else the platform's). `config.toml`
//! is read from `--config-dir`, else from the data folder when it holds
//! both, else from the platform's config folder. Each `--set` sets one setting over `config.toml`, the
//! stored settings, and `BITWIRE_*` variables. A refused start exits with
//! `bw_core::exit` codes: 3 when another engine runs, 78 when a settings
//! layer is invalid, 1 otherwise; 2 is a usage error. A refused start
//! writes `bw_core::exit::Refused`'s marked line first, which clients read,
//! then the refusal and its notices for a person.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bw_core::paths::{self, Endpoint};
use bw_crash::{Process, Reports, Switch};
use bw_engine::{Engine, EngineConfig};
use bw_rpc_client::location;
use tokio::sync::watch;
use warnings::write_warnings;

mod warnings;

const USAGE: &str = "usage: bitwired [--data-dir <path>] [--config-dir <path>] [--download-dir <path>] [--set <key>=<value>]...";

#[derive(Default)]
struct Args {
    data_dir: Option<PathBuf>,
    config_dir: Option<PathBuf>,
    download_dir: Option<PathBuf>,
    settings: Vec<(String, String)>,
}

fn parse_args() -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        let slot = match flag.as_str() {
            "--data-dir" => &mut parsed.data_dir,
            "--config-dir" => &mut parsed.config_dir,
            "--download-dir" => &mut parsed.download_dir,
            "--set" => {
                add_setting(&mut parsed.settings, &value)?;
                continue;
            }
            _ => return Err(USAGE.into()),
        };
        if slot.replace(PathBuf::from(value)).is_some() {
            return Err(USAGE.into());
        }
    }
    Ok(parsed)
}

/// One `--set <key>=<value>`; a key set twice is refused.
fn add_setting(settings: &mut Vec<(String, String)>, flag: &str) -> Result<(), String> {
    let (key, value) = flag
        .split_once('=')
        .ok_or_else(|| format!("--set {flag}: expected <key>=<value>"))?;
    if settings.iter().any(|(set, _)| set == key) {
        return Err(format!("--set {key}: set more than once"));
    }
    settings.push((key.to_owned(), value.to_owned()));
    Ok(())
}

fn config_from_args() -> Result<EngineConfig, String> {
    let args = parse_args()?;
    let location = location::this_user(args.data_dir.as_deref())
        .ok_or("no per-user data folder on this system; pass --data-dir")?;
    let mut config = EngineConfig::at(location);
    if let Some(dir) = args.download_dir {
        config.download_dir = std::path::absolute(dir).map_err(|error| error.to_string())?;
    }
    if let Some(dir) = args.config_dir {
        config.config_dir = std::path::absolute(dir).map_err(|error| error.to_string())?;
    }
    config.settings_flags = args.settings;
    Ok(config)
}

/// A `config.toml` left in the data folder is not read once the settings
/// folder is another; it is neither moved nor deleted.
fn old_config_notice(config: &EngineConfig) -> Option<String> {
    let old = paths::config_file(&config.data_dir);
    let is_unread = config.config_dir != config.data_dir && old.is_file();
    is_unread.then(|| {
        let current = paths::config_file(&config.config_dir);
        format!(
            "notice: {} is not read; settings come from {}",
            old.display(),
            current.display()
        )
    })
}

/// How long exit waits for work left on blocking threads, such as a
/// plugin still compiling, which cannot be cancelled (PLUGINS §8.1).
/// Tokio's runtime waits for such work without end when dropped; past
/// this the engine exits without it.
const EXIT_WAIT: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    // A panic here ends the engine; one in a task the runtime catches.
    let _main = bw_crash::fatal_here();
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            say(format_args!("the async runtime did not start: {error}"));
            return ExitCode::FAILURE;
        }
    };
    let code = runtime.block_on(serve());
    runtime.shutdown_timeout(EXIT_WAIT);
    // A clean exit: the crash reports are pruned as a finished run's.
    bw_crash::end_runs();
    code
}

async fn serve() -> ExitCode {
    let config = match config_from_args() {
        Ok(config) => config,
        Err(message) => {
            say(format_args!("{message}"));
            return ExitCode::from(2);
        }
    };
    let notice = old_config_notice(&config);
    let reports = Reports::in_data_dir(&config.data_dir);
    let crash_reports = bw_crash::install(reports, Process::Engine, Arc::new(bw_crash::system_wall));
    let engine = match Engine::start(config).await {
        Ok(engine) => engine,
        Err(error) => {
            write_line(format_args!("{}", error.refused().line()));
            say(format_args!("{error}"));
            notice.iter().for_each(|notice| say(format_args!("{notice}")));
            return ExitCode::from(error.exit_code());
        }
    };
    notice.iter().for_each(|notice| say(format_args!("{notice}")));
    for notice in engine.policy_notices() {
        say(format_args!("warning: {notice}"));
    }
    tokio::spawn(keep_crash_reports(engine.crash_reports(), crash_reports));
    say(format_args!("listening on {}", shown(engine.endpoint())));
    tokio::spawn(write_warnings(engine.warnings(), |line| {
        say(format_args!("warning: {line}"));
    }));
    tokio::select! {
        () = wait_for_stop_signal() => {}
        () = engine.stop_requested() => {}
    }
    engine.shutdown().await;
    ExitCode::SUCCESS
}

fn shown(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    }
}

/// Keeps the panic hook's switch at `telemetry.crash_reports` as the
/// engine changes it (FEATURES F-7.3).
async fn keep_crash_reports(mut setting: watch::Receiver<bool>, switch: Switch) {
    loop {
        switch.set(*setting.borrow_and_update());
        if setting.changed().await.is_err() {
            return;
        }
    }
}

/// One line on stderr. Nobody may be reading it any more, as when the
/// `bitwire` that started this engine has ended, so a failed write is
/// dropped instead of ending the engine.
fn say(line: std::fmt::Arguments<'_>) {
    write_line(format_args!("bitwired: {line}"));
}

fn write_line(line: std::fmt::Arguments<'_>) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

async fn wait_for_stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
