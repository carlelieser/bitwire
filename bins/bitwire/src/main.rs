//! Bitwire command-line client.

use std::process::ExitCode;

use bitwire::{Console, LocalEngine};

#[tokio::main]
async fn main() -> ExitCode {
    let mut out = std::io::stdout();
    let mut err = std::io::stderr();
    let mut console = Console::new(&mut out, &mut err);
    let connector = |global: &_| LocalEngine::new(global).keeping_crash_reports();
    ExitCode::from(bitwire::run(std::env::args_os(), &mut console, connector).await)
}
