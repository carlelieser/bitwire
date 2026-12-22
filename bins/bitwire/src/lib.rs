//! Bitwire command-line client (FEATURES F-5.2): parses a command line,
//! connects to the engine, and prints what it answers.

mod cli;
mod config;
mod connect;
mod console;
pub mod exit;
mod failure;

use std::ffi::OsString;

use clap::Parser;

pub use cli::GlobalArgs;
pub use connect::{
    Connect, Deadlines, Engine, Exited, Launch, Launched, LocalEngine, Process, Session, Start,
};
pub use console::Console;
pub use failure::Failure;

use cli::{Cli, Command};

/// Runs one command line and returns the exit status; results go to
/// `console`'s stdout, errors to its stderr. `connector` is built from the
/// global options once they are read.
pub async fn run<C: Connect>(
    args: impl IntoIterator<Item = OsString>,
    console: &mut Console<'_>,
    connector: impl FnOnce(&GlobalArgs) -> C,
) -> u8 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => return usage(&error, console),
    };
    let connector = connector(&cli.global);
    let outcome = execute(&cli, &connector).await;
    for line in connector.detail() {
        console.note(&line);
    }
    let shown = match outcome {
        Ok(_) if cli.global.quiet => Ok(()),
        Ok(text) => console.result(&text).map_err(|error| Failure::unwritten(&error)),
        Err(failure) => Err(failure),
    };
    match shown {
        Ok(()) => exit::SUCCESS,
        Err(failure) => {
            console.failure(&failure);
            failure.code
        }
    }
}

async fn execute(cli: &Cli, connector: &impl Connect) -> Result<String, Failure> {
    match &cli.command {
        Command::Config { command } => config::run(command, cli.global.json, connector).await,
    }
}

fn usage(error: &clap::Error, console: &mut Console<'_>) -> u8 {
    let text = error.render().to_string();
    if error.use_stderr() {
        console.usage(&text);
        exit::USAGE
    } else {
        match console.result(text.trim_end()) {
            Ok(()) => exit::SUCCESS,
            Err(error) => {
                let failure = Failure::unwritten(&error);
                console.failure(&failure);
                failure.code
            }
        }
    }
}
