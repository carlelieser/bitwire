use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};

use crate::queue::QueueCommand;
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
    /// Add downloads
    #[command(
        long_about = "Add downloads.\n\nEach link becomes a download in the queue. A link already in downloads is skipped, unless the duplicate question or --on-duplicate says to add it again or replace it.",
        after_help = "Examples:\n  bitwire add https://example.com/big.iso --dir ~/iso --queue night\n  bitwire add https://example.com/a.zip https://example.com/b.zip --on-duplicate add\n  bitwire add https://example.com/a.zip --name a.zip --header 'Authorization: Bearer token' --paused"
    )]
    Add(AddArgs),
    /// Download one link in the foreground
    #[command(
        long_about = "Download one link in the foreground.\n\nThe download is added and followed until it is done or fails, and the command exits with its status. On a terminal its progress is one line redrawn in place; elsewhere a plain line every 5 s.",
        after_help = "Examples:\n  bitwire get https://example.com/big.iso\n  bitwire get https://example.com/file.tar.zst -o ./file.tar.zst"
    )]
    Get(GetArgs),
    /// List downloads
    #[command(
        after_help = "Examples:\n  bitwire ls --state downloading\n  bitwire ls --all --queue night --json"
    )]
    Ls(LsArgs),
    /// Watch downloads live
    #[command(
        long_about = "Watch downloads live.\n\nA full-screen view of every download: the header counts the active ones and their combined speed, the table lists them, and keys pause, retry, remove, filter, and sort. It refreshes as the engine reports, and reaches out again if the engine goes away.",
        after_help = "Examples:\n  bitwire watch\n  bitwire watch --json"
    )]
    Watch,
    /// Show one download in detail
    #[command(after_help = "Examples:\n  bitwire show 01HF8Q2K\n  bitwire show 01HF8Q2K --log")]
    Show(ShowArgs),
    /// Pause downloads
    #[command(after_help = "Examples:\n  bitwire pause 01HF8Q2K\n  bitwire pause 01HF8Q2K 01HG0A1B")]
    Pause(JobsArgs),
    /// Queue paused downloads again
    #[command(after_help = "Examples:\n  bitwire resume 01HF8Q2K\n  bitwire resume 01HF8Q2K 01HG0A1B")]
    Resume(JobsArgs),
    /// Queue failed downloads again
    #[command(after_help = "Examples:\n  bitwire retry 01HF8Q2K\n  bitwire retry 01HF8Q2K 01HG0A1B")]
    Retry(JobsArgs),
    /// Remove downloads from the list
    #[command(
        long_about = "Remove downloads from the list.\n\nFinished files stay where they are, or go to the Trash with --trash. A download that is not finished needs --cancel, which also deletes its partial data. Asks first on a terminal; elsewhere it needs --yes.",
        after_help = "Examples:\n  bitwire rm 01HF8Q2K --trash\n  bitwire rm 01HF8Q2K 01HG0A1B --cancel --yes"
    )]
    Rm(RmArgs),
    /// Move downloads to another queue or place in their queue
    #[command(
        after_help = "Examples:\n  bitwire mv 01HF8Q2K --queue night\n  bitwire mv 01HF8Q2K --before 01HG0A1B"
    )]
    Mv(MvArgs),
    /// Show or set the download speed limit
    #[command(
        long_about = "Show or set the download speed limit.\n\nWith no speed, prints the limits. A speed is a number with an optional unit per second: K, M, G (decimal) or Ki, Mi, Gi (binary), such as 5M or 512Ki. off removes the limit.",
        after_help = "Examples:\n  bitwire limit 5M\n  bitwire limit off --queue night"
    )]
    Limit(LimitArgs),
    /// List, create, change, and delete queues
    #[command(
        long_about = "List, create, change, and delete queues.\n\nWith no subcommand, lists them. Queues are named ignoring case. Speed limits are set with 'bitwire limit --queue'.",
        after_help = "Examples:\n  bitwire queue create night --at-once 2 --dir ~/night\n  bitwire queue rm night --yes"
    )]
    Queue {
        #[command(subcommand)]
        command: Option<QueueCommand>,
    },
    /// Read and change the engine's settings
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Show or control the engine
    #[command(
        long_about = "Show or control the engine.\n\nstatus prints its version, uptime, data folder, and connected clients. start, stop, and restart control whether it is running; restart stops it and starts it again, so downloads pick up where they left off.",
        after_help = "Examples:\n  bitwire engine status\n  bitwire engine restart"
    )]
    Engine {
        #[command(subcommand)]
        command: EngineCommand,
    },
    /// Set up browser integration
    #[command(
        long_about = "Set up browser integration.\n\nRegisters the native-messaging host with each browser found, and repairs a registration that is missing or stale.",
        after_help = "Examples:\n  bitwire integrate browser\n  bitwire integrate browser --json"
    )]
    Integrate {
        #[command(subcommand)]
        command: IntegrateCommand,
    },
    /// Print the shell completion script
    #[command(
        after_help = "Examples:\n  bitwire completions zsh > ~/.zfunc/_bitwire\n  bitwire completions bash > ~/.local/share/bash-completion/completions/bitwire"
    )]
    Completions(CompletionsArgs),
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

#[derive(Debug, Subcommand)]
pub enum IntegrateCommand {
    /// Register the native-messaging host with each browser found
    Browser,
}

#[derive(Debug, Subcommand)]
pub enum EngineCommand {
    /// Print the engine's version, uptime, data folder, and clients
    Status,
    /// Start the engine
    Start,
    /// Stop the engine
    Stop,
    /// Stop the engine and start it again
    Restart,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Links to download
    #[arg(required = true, value_name = "LINK")]
    pub links: Vec<String>,
    /// Save into this folder, instead of the queue's or the default one
    #[arg(long, value_name = "PATH")]
    pub dir: Option<PathBuf>,
    /// The file's name, instead of the one the server suggests; one link only
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
    /// The file's checksum, as algorithm:hex or bare hex, checked when it is done; one link only
    #[arg(long, value_name = "CHECKSUM")]
    pub checksum: Option<String>,
    /// Add them to this queue, by name
    #[arg(long, value_name = "NAME")]
    pub queue: Option<String>,
    /// An extra request header as Name: value, sent with every request; repeat it for more
    #[arg(long, value_name = "HEADER")]
    pub header: Vec<String>,
    /// The User-Agent to send, in place of Bitwire's own
    #[arg(long, value_name = "AGENT")]
    pub user: Option<String>,
    /// Add them paused, until resumed
    #[arg(long)]
    pub paused: bool,
    /// Add them as private downloads (F-7.3)
    #[arg(long)]
    pub private: bool,
    /// What to do with a link already in downloads; skip when left out
    #[arg(long, value_enum, value_name = "WHAT")]
    pub on_duplicate: Option<Duplicate>,
}

/// `--on-duplicate`: what `job.add` does with a link a download has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Duplicate {
    Skip,
    Add,
    Replace,
}

#[derive(Debug, Args)]
pub struct GetArgs {
    /// Link to download
    #[arg(required = true, value_name = "LINK")]
    pub link: String,
    /// Save to this file, instead of the queue's or the default place
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Keep the partial file when the download is cancelled
    #[arg(long)]
    pub keep_partial: bool,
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

#[derive(Debug, Args)]
pub struct JobsArgs {
    /// Downloads, each by its id or 4 to 26 characters of its start
    #[arg(required = true, value_name = "JOB")]
    pub jobs: Vec<String>,
}

#[derive(Debug, Args)]
pub struct RmArgs {
    /// Downloads, each by its id or 4 to 26 characters of its start
    #[arg(required = true, value_name = "JOB")]
    pub jobs: Vec<String>,
    /// Also remove downloads that are not finished, deleting their partial data
    #[arg(long)]
    pub cancel: bool,
    /// Move finished files to the Trash instead of keeping them
    #[arg(long)]
    pub trash: bool,
    /// Do not ask first
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("place").required(true).multiple(true).args(["queue", "before", "first", "last"])))]
pub struct MvArgs {
    /// Downloads, each by its id or 4 to 26 characters of its start
    #[arg(required = true, value_name = "JOB")]
    pub jobs: Vec<String>,
    /// Move them to this queue, by name
    #[arg(long, value_name = "NAME")]
    pub queue: Option<String>,
    /// Put them just before this download
    #[arg(long, value_name = "JOB", conflicts_with_all = ["first", "last"])]
    pub before: Option<String>,
    /// Put them first in their queue
    #[arg(long, conflicts_with = "last")]
    pub first: bool,
    /// Put them last in their queue
    #[arg(long)]
    pub last: bool,
}

#[derive(Debug, Args)]
pub struct LimitArgs {
    /// A speed per second, such as 5M or 512Ki, or off
    #[arg(value_name = "RATE", allow_hyphen_values = true)]
    pub rate: Option<String>,
    /// Show or set this queue's limit, by name
    #[arg(long, value_name = "NAME")]
    pub queue: Option<String>,
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    /// The shell to complete in
    #[arg(value_enum)]
    pub shell: ShellName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ShellName {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    PowerShell,
}
