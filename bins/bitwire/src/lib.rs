//! Bitwire command-line client (FEATURES F-5.2): parses a command line,
//! connects to the engine, and prints what it answers.

mod cli;
mod clock;
mod config;
mod connect;
mod console;
pub mod exit;
mod failure;
mod ls;
mod output;
mod prefix;
mod queues;
mod reference;
mod show;
mod state;
mod table;
mod units;

use std::ffi::OsString;

use clap::Parser;

pub use cli::GlobalArgs;
pub use connect::{
    Connect, Deadlines, Engine, Exited, Launch, Launched, LocalEngine, Process, Session, Start,
};
pub use console::{Console, Terminal};
pub use failure::Failure;

use cli::{Cli, Color, Command};
use console::Printed;
use output::Output;
use table::Layout;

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
    let output = output_of(&cli.global, console.terminal());
    let outcome = execute(&cli, output, &connector).await;
    for line in connector.detail() {
        console.note(&line);
    }
    let shown = match outcome {
        Ok(_) if cli.global.quiet => Ok(()),
        Ok(printed) => show_printed(console, &printed),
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

fn show_printed(console: &mut Console<'_>, printed: &Printed) -> Result<(), Failure> {
    console
        .result(&printed.out)
        .map_err(|error| Failure::unwritten(&error))?;
    if let Some(notice) = &printed.notice {
        console.notice(notice);
    }
    Ok(())
}

async fn execute(cli: &Cli, output: Output, connector: &impl Connect) -> Result<Printed, Failure> {
    match &cli.command {
        Command::Config { command } => config::run(command, cli.global.json, connector)
            .await
            .map(Printed::from),
        Command::Ls(args) => ls::run(args, output, connector).await,
        Command::Show(args) => show::run(args, output, connector).await,
    }
}

/// `--color auto` colors a terminal that `NO_COLOR` leaves alone.
fn output_of(global: &GlobalArgs, terminal: Terminal) -> Output {
    let is_color = match global.color {
        Color::Always => true,
        Color::Never => false,
        Color::Auto => terminal.width.is_some() && !terminal.has_no_color,
    };
    Output {
        is_json: global.json,
        layout: Layout {
            width: terminal.width,
            is_color,
        },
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
