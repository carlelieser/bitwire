//! The command line (FEATURES F-5.2).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::state::StateName;

#[derive(Debug, Parser)]
#[command(name = "bitwire", version, about = "Bitwire command-line client")]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Args)]
pub struct GlobalArgs {
    /// Print one JSON document instead of text
    #[arg(long, global = true)]
    pub json: bool,
    /// Do not start the engine when it is not running
    #[arg(long, global = true)]
    pub no_spawn: bool,
    /// The engine's data folder, instead of the per-user one
    #[arg(long, global = true, value_name = "PATH")]
    pub data_dir: Option<PathBuf>,
    /// Print errors only
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    /// Also print each request to the engine and how long it took
    #[arg(short, long, global = true)]
    pub verbose: bool,
    /// When to color output; NO_COLOR set means never under auto
    #[arg(long, global = true, value_enum, default_value_t = Color::Auto, value_name = "WHEN")]
    pub color: Color,
}

/// `--color`: the commands that color, as `ls`, follow it; `config` prints no
/// color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Color {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List downloads
    #[command(
        after_help = "Examples:\n  bitwire ls --state downloading\n  bitwire ls --all --queue night --json"
    )]
    Ls(LsArgs),
    /// Show one download in detail
    #[command(
        after_help = "Examples:\n  bitwire show 01HF8Q2K\n  bitwire show 01HF8Q2K --log"
    )]
    Show(ShowArgs),
    /// Read and change the engine's settings
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print every setting
    #[command(after_help = "Examples:\n  bitwire config show\n  bitwire config show --effective --json")]
    Show {
        /// Also say which layer each value comes from, and what the managed policy leaves out
        #[arg(long)]
        effective: bool,
    },
    /// Print one setting's value
    #[command(
        after_help = "Examples:\n  bitwire config get connections.per_job\n  bitwire config get limits.download --json"
    )]
    Get { key: String },
    /// Change one setting and keep it
    #[command(
        long_about = "Change one setting and keep it.\n\nText, numbers, and true or false are written as they are. A list is comma-separated text, and empty text is the empty list. categories.builtin and categories.user are JSON. limits.download takes a speed such as 5MB, or unlimited.",
        after_help = "Examples:\n  bitwire config set connections.per_job 12\n  bitwire config set tls.insecure_hosts a.example,b.example"
    )]
    Set { key: String, value: String },
    /// Put settings back to what the other layers give
    #[command(
        long_about = "Put settings back to what the other layers give: the config file's value, or the default.\n\nWith no key, every setting is reset except the category lists, categories.builtin and categories.user, which are the person's own and are reset only when named.",
        after_help = "Examples:\n  bitwire config reset connections.per_job\n  bitwire config reset"
    )]
    Reset { keys: Vec<String> },
}

#[derive(Debug, Args)]
pub struct LsArgs {
    /// Only downloads in this state; repeat the option or separate states with commas
    #[arg(long, value_enum, value_delimiter = ',', value_name = "STATE")]
    pub state: Vec<StateName>,
    /// Only downloads in this queue, by name
    #[arg(long, value_name = "NAME")]
    pub queue: Option<String>,
    /// Include downloads that are over (completed and failed)
    #[arg(long)]
    pub all: bool,
    /// Print at most this many downloads
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: Option<u32>,
    /// Only downloads in this category
    #[arg(long, value_name = "CATEGORY")]
    pub category: Option<String>,
    /// Only downloads whose name, link, or path has words starting with these
    #[arg(long, value_name = "TEXT")]
    pub search: Option<String>,
}

#[derive(Debug, Args)]
pub struct ShowArgs {
    /// A download's id, or 4 to 26 characters of its start
    pub job: String,
    /// Print the whole log, not its last 20 lines
    #[arg(long)]
    pub log: bool,
}
