//! Bitwire command-line client.

use std::process::ExitCode;

use bitwire::{Console, LocalEngine, Terminal, Terminals};

#[tokio::main]
async fn main() -> ExitCode {
    // A panic here ends the command.
    let _main = bw_crash::fatal_here();
    let mut out = std::io::stdout();
    let mut err = std::io::stderr();
    let mut answers = std::io::stdin().lock();
    let mut console = Console::new(&mut out, &mut err)
        .with_terminal(Terminal::detect())
        .asking(Terminals::detect(), &mut answers);
    let connector = |global: &_| LocalEngine::new(global).keeping_crash_reports();
    let code = bitwire::run(std::env::args_os(), &mut console, connector).await;
    // A clean exit: the crash reports are pruned as a finished run's.
    bw_crash::end_runs();
    ExitCode::from(code)
}
