mod add;
mod cli;
mod clock;
mod completions;
mod config;
mod confirm;
mod connect;
mod console;
mod engine;
pub mod exit;
mod failure;
mod folder;
mod get;
mod home;
mod integrate;
mod jobs;
mod keys;
mod limit;
mod ls;
mod output;
mod prefix;
mod queue;
mod queues;
mod reference;
mod show;
mod state;
mod table;
mod units;
mod warnings;
pub mod watch;

use std::ffi::OsString;

use clap::Parser;

pub use cli::GlobalArgs;
pub use connect::{
    Connect, Deadlines, Engine, Exited, Launch, Launched, LocalEngine, Process, Session, Start,
};
pub use console::{Console, Terminal, Terminals};
pub use failure::Failure;
pub use home::Home;
pub use keys::KeySource;

use cli::{Cli, Color, Command};
use console::Printed;
use output::{Ctx, Output};
use table::Layout;

/// `connector` is built from the global options once they are read.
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
    let outcome = execute(&cli, Ctx::new(output, &connector), console).await;
    for line in connector.detail() {
        console.note(&line);
    }
    if !cli.global.quiet {
        warnings::say(console, &connector.start_warnings());
    }
    let shown = match outcome {
        Ok(printed) => show_printed(console, &printed, cli.global.quiet),
        Err(failure) => Err(failure),
    };
    match shown {
        Ok(code) => code,
        Err(failure) => {
            console.failure(&failure);
            failure.code
        }
    }
}

/// `-q` keeps only the `error:` lines.
fn show_printed(console: &mut Console<'_>, printed: &Printed, is_quiet: bool) -> Result<u8, Failure> {
    if !is_quiet {
        console
            .result(&printed.out)
            .map_err(|error| Failure::unwritten(&error))?;
    }
    for failure in &printed.errors {
        console.failure(failure);
    }
    if let Some(ended) = &printed.ended {
        console.failure(ended);
    }
    if let Some(notice) = printed.notice.as_ref().filter(|_| !is_quiet) {
        console.notice(notice);
    }
    Ok(printed.code)
}

async fn execute(
    cli: &Cli,
    ctx: Ctx<'_, impl Connect>,
    console: &mut Console<'_>,
) -> Result<Printed, Failure> {
    match &cli.command {
        Command::Add(args) => add::run(args, ctx, console).await,
        Command::Get(args) => get::run(args, ctx, console).await,
        Command::Config { command } => config::run(command, cli.global.json, ctx.connector).await,
        Command::Engine { command } => engine::run(command, &cli.global, ctx, console).await,
        Command::Integrate { command } => Ok(integrate::run(command, &cli.global, cli.global.json)?),
        Command::Ls(args) => ls::run(args, ctx.output, ctx.connector).await,
        Command::Watch => watch::run(ctx, console).await,
        Command::Show(args) => show::run(args, ctx.output, ctx.connector).await,
        Command::Pause(args) => jobs::control::run(jobs::PAUSE, args, ctx).await,
        Command::Resume(args) => jobs::control::run(jobs::RESUME, args, ctx).await,
        Command::Retry(args) => jobs::control::run(jobs::RETRY, args, ctx).await,
        Command::Rm(args) => jobs::rm::run(args, ctx, console).await,
        Command::Mv(args) => jobs::mv::run(args, ctx).await,
        Command::Limit(args) => limit::run(args, ctx).await,
        Command::Queue { command } => queue::run(command.as_ref(), ctx, console).await,
        Command::Completions(args) => Ok(completions::run(args)),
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
        is_quiet: global.quiet,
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
