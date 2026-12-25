//! Bitwire command-line client.

use std::process::ExitCode;

use bitwire::{Console, LocalEngine, Terminal, Terminals};

#[tokio::main]
async fn main() -> ExitCode {
    let mut out = std::io::stdout();
    let mut err = std::io::stderr();
    let mut answers = std::io::stdin().lock();
    let mut console = Console::new(&mut out, &mut err)
        .with_terminal(Terminal::detect())
        .asking(Terminals::detect(), &mut answers);
    ExitCode::from(bitwire::run(std::env::args_os(), &mut console, LocalEngine::new).await)
}
