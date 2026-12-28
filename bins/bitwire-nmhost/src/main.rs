//! `bitwire-nmhost <caller>`: the host the browser starts. The caller the
//! browser passes in argv is checked first; a caller not on the list, and a
//! run with no such argument, exit 2. The port closes with exit 0, and a
//! frame the host could not read exits 3.

#![windows_subsystem = "windows"]

use std::ffi::OsString;
use std::process::ExitCode;
use std::sync::Arc;

use bitwire_nmhost::caller::{self, Caller};
use bitwire_nmhost::engine::AtLocation;
use bitwire_nmhost::open;
use bitwire_nmhost::relay::{self, Host};

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let Some(caller) = caller::caller(&argv) else {
        return ExitCode::from(2);
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(_) => return ExitCode::FAILURE,
    };
    let code = runtime.block_on(run(caller));
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    code
}

async fn run(caller: Caller) -> ExitCode {
    let data_dir = bw_rpc_client::location::this_user(None).map(|location| location.data().to_owned());
    let engine: Arc<dyn bitwire_nmhost::engine::Engine> = Arc::new(AtLocation);
    let launch: open::Launch = Arc::new(open::start);
    let mut host = Host::new(caller, data_dir, engine, launch);
    let mut input = tokio::io::stdin();
    let mut output = tokio::io::stdout();
    let exit = relay::serve(&mut input, &mut output, &mut host).await;
    ExitCode::from(match exit {
        relay::Exit::Closed => 0,
        relay::Exit::Protocol => 3,
    })
}
