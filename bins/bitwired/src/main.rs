//! Bitwire engine daemon.
//!
//! `bitwired [--data-dir <path>] [--download-dir <path>]` starts the engine, prints where it
//! listens, and runs until interrupted or terminated.

use std::path::PathBuf;
use std::process::ExitCode;

use bw_core::paths::Endpoint;
use bw_engine::{Engine, EngineConfig, StartError};

const USAGE: &str = "usage: bitwired [--data-dir <path>] [--download-dir <path>]";

fn config_from_args() -> Result<EngineConfig, String> {
    let mut data_dir = None;
    let mut download_dir = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let slot = match flag.as_str() {
            "--data-dir" => &mut data_dir,
            "--download-dir" => &mut download_dir,
            _ => return Err(USAGE.into()),
        };
        let value = args.next().ok_or(USAGE)?;
        if slot.replace(PathBuf::from(value)).is_some() {
            return Err(USAGE.into());
        }
    }
    let mut config = match data_dir {
        Some(dir) => EngineConfig::for_data_dir(dir),
        None => EngineConfig::default_location()
            .ok_or("no per-user data folder on this system; pass --data-dir")?,
    };
    if let Some(dir) = download_dir {
        config.download_dir = std::path::absolute(dir).map_err(|error| error.to_string())?;
    }
    Ok(config)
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
    let engine = match Engine::start(config).await {
        Ok(engine) => engine,
        Err(error @ StartError::AlreadyRunning(_)) => {
            eprintln!("bitwired: {error}");
            return ExitCode::from(3);
        }
        Err(error) => {
            eprintln!("bitwired: {error}");
            return ExitCode::FAILURE;
        }
    };
    let endpoint = match engine.endpoint() {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    };
    eprintln!("bitwired: listening on {endpoint}");
    tokio::select! {
        () = wait_for_stop_signal() => {}
        () = engine.stop_requested() => {}
    }
    engine.shutdown().await;
    ExitCode::SUCCESS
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
