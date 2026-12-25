//! The arguments of `bitwire queue`, one subcommand per `queue.*` method.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{ArgGroup, Args, Subcommand};

#[derive(Debug, Subcommand)]
pub enum QueueCommand {
    /// List the queues, the default first
    Ls,
    /// Create a queue
    Create(QueueCreateArgs),
    /// Rename a queue or change how many downloads it runs at once or its folder
    Set(QueueSetArgs),
    /// Delete a queue; its downloads move to the default queue
    Rm(QueueRmArgs),
    /// Place a queue among the others; the default queue stays first
    Move(QueueMoveArgs),
    /// Hold a queue and pause its unfinished downloads
    Pause(QueueArgs),
    /// Release a queue and queue again the downloads its pause paused
    Resume(QueueArgs),
}

#[derive(Debug, Args)]
pub struct QueueArgs {
    /// The queue, by name
    pub name: String,
}

#[derive(Debug, Args)]
pub struct QueueCreateArgs {
    /// The new queue's name
    pub name: String,
    /// How many of its downloads run at once
    #[arg(long, value_name = "N", default_value_t = 3)]
    pub at_once: u16,
    /// Save its downloads into this folder, instead of the default one
    #[arg(long, value_name = "PATH")]
    pub dir: Option<PathBuf>,
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("change").required(true).multiple(true).args(["new_name", "at_once", "dir"])))]
pub struct QueueSetArgs {
    /// The queue, by name
    pub name: String,
    /// Rename it
    #[arg(long = "name", value_name = "NEW")]
    pub new_name: Option<String>,
    /// How many of its downloads run at once
    #[arg(long, value_name = "N")]
    pub at_once: Option<u16>,
    /// Save its downloads into this folder; '' uses the default one again
    #[arg(long, value_name = "PATH")]
    pub dir: Option<OsString>,
}

#[derive(Debug, Args)]
pub struct QueueRmArgs {
    /// The queue, by name
    pub name: String,
    /// Do not ask first
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("place").required(true).args(["before", "first", "last"])))]
pub struct QueueMoveArgs {
    /// The queue, by name
    pub name: String,
    /// Put it just before this queue, by name
    #[arg(long, value_name = "NAME")]
    pub before: Option<String>,
    /// Put it first among the queues after the default one
    #[arg(long)]
    pub first: bool,
    /// Put it last
    #[arg(long)]
    pub last: bool,
}
