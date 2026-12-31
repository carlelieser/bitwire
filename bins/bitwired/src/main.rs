//! Bitwire engine daemon.
//!
//! `bitwired [--data-dir <path>] [--config-dir <path>] [--download-dir <path>] [--set <key>=<value>]... [--restore-backup]`
//! `--restore-backup` copies the newest pre-migration backup over the database and exits without starting.
//! Folders are found as ARCHITECTURE §8.2 has them. Each `--set` sets one
//! setting over `config.toml`, the stored settings, and `BITWIRE_*`
//! variables. A refused start exits with a `bw_core::exit` code:
//! - 3, another engine runs with the data folder;
//! - 65, the database was written by a newer engine;
//! - 78, a settings layer is invalid, a relative folder among them; 79,
//!   the managed policy;
//! - 80, the data folder is another user's; 81, it could not be read or
//!   made private; 82, its drive keeps nothing private; 83, others could
//!   change it, or `config.toml` or Bitwire's own folder for it;
//! - 1 for any other refusal, and 2 for a usage error.
//!
//! A path is named on stderr only when it is a terminal: off one, as when a
//! client or a service manager reads it, each own path is named by its
//! folder's role.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bw_core::api::settings::CONFIG_NOT_PRIVATE_HINT;
use bw_core::own_path::OwnLine;
use bw_crash::{Process, Reports, Switch};
use bw_engine::{Engine, EngineConfig, Listening, OldConfig};
use bw_rpc_client::location;
use tokio::sync::watch;
use warnings::write_warnings;

mod warnings;

const USAGE: &str = "usage: bitwired [--data-dir <path>] [--config-dir <path>] [--download-dir <path>] [--set <key>=<value>]... [--restore-backup]";

#[derive(Default)]
struct Args {
    data_dir: Option<PathBuf>,
    config_dir: Option<PathBuf>,
    download_dir: Option<PathBuf>,
    settings: Vec<(String, String)>,
    restore_backup: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--restore-backup" {
            if parsed.restore_backup {
                return Err(USAGE.into());
            }
            parsed.restore_backup = true;
            continue;
        }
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

/// A key set twice is refused.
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
    let location = location::flagged(args.data_dir.as_deref(), args.config_dir)
        .ok_or("no per-user data folder on this system; pass --data-dir")?;
    let mut config = EngineConfig::at(location);
    if let Some(dir) = args.download_dir {
        config.download_dir = dir;
    }
    config.settings_flags = args.settings;
    Ok(config)
}

/// Work left on blocking threads, such as a plugin still compiling, cannot be
/// cancelled, and Tokio waits for it without end when dropped (PLUGINS §8.1).
const EXIT_WAIT: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    // A panic here ends the engine; one in a task the runtime catches.
    let _main = bw_crash::fatal_here();
    if std::env::args().any(|arg| arg == "--restore-backup") {
        return restore_backup();
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            say(format_args!("the async runtime did not start: {error}"));
            return ExitCode::FAILURE;
        }
    };
    let code = runtime.block_on(serve());
    runtime.shutdown_timeout(EXIT_WAIT);
    // The crash reports are pruned as a finished run's.
    bw_crash::end_runs();
    code
}

/// `bitwired --restore-backup [--data-dir <path>]`: restores the newest
/// pre-migration backup and exits, without starting the engine.
fn restore_backup() -> ExitCode {
    let mut data_dir: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--data-dir" {
            let Some(value) = args.next() else {
                return ExitCode::from(2);
            };
            if data_dir.replace(PathBuf::from(value)).is_some() {
                return ExitCode::from(2);
            }
        }
    }
    let Some(location) = location::flagged(data_dir.as_deref(), None) else {
        say(format_args!(
            "no per-user data folder on this system; pass --data-dir"
        ));
        return ExitCode::from(2);
    };
    let database = location.data().join(bw_core::paths::DATABASE);
    match bw_store_sqlite::restore_backup(&database) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say(format_args!("restore-backup failed: {error}"));
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> ExitCode {
    let config = match config_from_args() {
        Ok(config) => config,
        Err(message) => {
            say(format_args!("{message}"));
            return ExitCode::from(2);
        }
    };
    let is_terminal = std::io::stderr().is_terminal();
    let notice = OldConfig::of(&config);
    let listening = Listening::of(&config);
    let engine = match Engine::start(config).await {
        Ok(engine) => engine,
        Err(error) => return refused(&error, notice.as_ref(), is_terminal),
    };
    let crash_reports = crash_hook(&engine);
    notice
        .iter()
        .for_each(|notice| say(format_args!("{}", notice.on_stderr(is_terminal))));
    if let Some(notice) = engine.data_folder_notice() {
        say(format_args!("{notice}"));
    }
    if let Some(warning) = engine.config_warning() {
        say(format_args!("warning: {}", warning.on_stderr(is_terminal)));
        say(format_args!("hint: {CONFIG_NOT_PRIVATE_HINT}"));
    }
    for notice in engine.policy_notices() {
        say(format_args!("warning: {notice}"));
    }
    tokio::spawn(keep_crash_reports(engine.crash_reports(), crash_reports));
    say(format_args!("{}", listening.on_stderr(is_terminal)));
    tokio::spawn(write_warnings(engine.warnings(), |line| {
        say(format_args!("warning: {line}"));
    }));
    shut_down_when_asked(engine).await;
    ExitCode::SUCCESS
}

/// A signal leaves an owed scrub to the next start (ARCHITECTURE §7.3).
async fn shut_down_when_asked(engine: Engine) {
    let is_forced = tokio::select! {
        () = wait_for_stop_signal() => true,
        () = engine.stop_requested() => false,
    };
    if is_forced {
        engine.shutdown_forced().await;
    } else {
        engine.shutdown().await;
    }
}

/// The log file's copy of a line is its `Display`, which writes the home
/// folder as `~`; never `on_stderr` or `refused()`.
fn refused(error: &bw_engine::StartError, notice: Option<&OldConfig>, is_terminal: bool) -> ExitCode {
    write_line(format_args!("{}", error.refused().line()));
    say(format_args!("{}", error.for_stderr(is_terminal)));
    notice
        .iter()
        .for_each(|notice| say(format_args!("{}", notice.on_stderr(is_terminal))));
    ExitCode::from(error.exit_code())
}

/// Installed once the engine has checked the folder, as it makes its own
/// folder and run lock there (ARCHITECTURE §9.1); no report is lost, as the
/// setting is only read by a started engine.
fn crash_hook(engine: &Engine) -> Switch {
    let reports = Reports::in_data_dir(engine.data_dir());
    bw_crash::install(reports, Process::Engine, Arc::new(bw_crash::system_wall))
}

async fn keep_crash_reports(mut setting: watch::Receiver<bool>, switch: Switch) {
    loop {
        switch.set(*setting.borrow_and_update());
        if setting.changed().await.is_err() {
            return;
        }
    }
}

/// Nobody may be reading stderr any more, as when the `bitwire` that started
/// this engine has ended, so a failed write is dropped instead of ending the
/// engine.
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
