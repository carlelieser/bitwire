use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::{Cli, CompletionsArgs, ShellName};
use crate::console::Printed;

/// Written from the same command tree that parses, so it needs no engine.
pub fn run(args: &CompletionsArgs) -> Printed {
    let mut script = Vec::new();
    clap_complete::generate(shell(args.shell), &mut Cli::command(), "bitwire", &mut script);
    Printed::from(String::from_utf8_lossy(&script).trim_end().to_owned())
}

fn shell(name: ShellName) -> Shell {
    match name {
        ShellName::Bash => Shell::Bash,
        ShellName::Zsh => Shell::Zsh,
        ShellName::Fish => Shell::Fish,
        ShellName::PowerShell => Shell::PowerShell,
    }
}
