//! Bitwire engine daemon.
//!
//! `bitwired [--data-dir <path>] [--config-dir <path>] [--download-dir <path>] [--set <key>=<value>]...`
//! starts the engine, prints where it listens, and runs until interrupted
//! or terminated. `config.toml` is read from `--config-dir`, else from the
//! data folder when `--data-dir` is given, else from the platform's config
//! folder. Each `--set` sets one setting over `config.toml`, the
//! stored settings, and `BITWIRE_*` variables. A refused start exits with
//! `bw_core::exit` codes: 3 when another engine runs, 78 when a settings
//! layer is invalid, 1 otherwise; 2 is a usage error.

use std::path::PathBuf;
use std::process::ExitCode;

use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig};
use tokio::sync::broadcast::{self, error::RecvError};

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
    let mut config = match args.data_dir {
        Some(dir) => EngineConfig::for_data_dir(dir),
        None => EngineConfig::default_location()
            .ok_or("no per-user data folder on this system; pass --data-dir")?,
    };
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
fn warn_of_old_config(config: &EngineConfig) {
    let old = paths::config_file(&config.data_dir);
    if config.config_dir != config.data_dir && old.is_file() {
        let current = paths::config_file(&config.config_dir);
        eprintln!(
            "bitwired: notice: {} is not read; settings come from {}",
            old.display(),
            current.display()
        );
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = match config_from_args() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("bitwired: {message}");
            return ExitCode::from(2);
        }
    };
    warn_of_old_config(&config);
    let engine = match Engine::start(config).await {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("bitwired: {error}");
            return ExitCode::from(error.exit_code());
        }
    };
    for notice in engine.policy_notices() {
        eprintln!("bitwired: warning: {notice}");
    }
    let endpoint = match engine.endpoint() {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    };
    eprintln!("bitwired: listening on {endpoint}");
    tokio::spawn(log_warnings(engine.warnings()));
    tokio::select! {
        () = wait_for_stop_signal() => {}
        () = engine.stop_requested() => {}
    }
    engine.shutdown().await;
    ExitCode::SUCCESS
}

async fn log_warnings(mut warnings: broadcast::Receiver<String>) {
    loop {
        match warnings.recv().await {
            Ok(warning) => eprintln!("bitwired: warning: {warning}"),
            Err(RecvError::Lagged(missed)) => eprintln!("bitwired: warning: {missed} more warnings"),
            Err(RecvError::Closed) => return,
        }
    }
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
