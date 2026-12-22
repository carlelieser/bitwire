//! Reaching the engine: the running one, or one this starts unless told
//! not to (ARCHITECTURE §2).

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use bw_core::api::ClientInfo;
use bw_core::location::Location;
use bw_rpc_client::{Client, ClientError, location, read_token};

use crate::cli::GlobalArgs;
use crate::exit;
use crate::failure::Failure;

/// How many times a started engine is waited for, and how long between.
const START_ATTEMPTS: u32 = 50;
const START_POLL: Duration = Duration::from_millis(100);

/// A way to an engine that has said hello.
#[allow(async_fn_in_trait, reason = "only this crate and its tests implement it")]
pub trait Connect {
    async fn connect(&self) -> Result<Client, Failure>;
}

/// The engine of one data folder on this machine.
pub struct LocalEngine {
    data_dir: Option<PathBuf>,
    may_spawn: bool,
}

impl LocalEngine {
    pub fn new(global: &GlobalArgs) -> Self {
        Self {
            data_dir: global.data_dir.clone(),
            may_spawn: !global.no_spawn,
        }
    }

    /// Where the engine lives: `--data-dir`, else as `bitwired` finds it
    /// (ARCHITECTURE §8.2).
    fn location(&self) -> Result<Location, Failure> {
        let explicit = match &self.data_dir {
            Some(dir) => Some(std::path::absolute(dir).map_err(|error| {
                Failure::new(exit::USAGE, format!("--data-dir {}: {error}", dir.display()))
            })?),
            None => None,
        };
        location::this_user(explicit.as_deref()).ok_or_else(|| {
            Failure::new(exit::USAGE, "no per-user data folder on this system").hint("pass --data-dir.")
        })
    }

    async fn start_and_open(&self, config: &Location) -> Result<Client, Failure> {
        launch(config).map_err(|_| Failure::engine_unavailable())?;
        for _ in 0..START_ATTEMPTS {
            tokio::time::sleep(START_POLL).await;
            match open(config).await {
                Err(error) if is_absent(&error) => {}
                opened => return opened.map_err(Failure::from),
            }
        }
        Err(Failure::engine_unavailable())
    }
}

impl Connect for LocalEngine {
    async fn connect(&self) -> Result<Client, Failure> {
        let config = self.location()?;
        match open(&config).await {
            Err(error) if is_absent(&error) && self.may_spawn => self.start_and_open(&config).await,
            Err(error) if is_absent(&error) => Err(Failure::engine_unavailable()),
            opened => opened.map_err(Failure::from),
        }
    }
}

async fn open(config: &Location) -> Result<Client, ClientError> {
    let token = read_token(&config.data)?;
    let mut client = Client::connect(&location::endpoint(&config.data)).await?;
    let info = ClientInfo {
        name: "bitwire".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    };
    client.hello(&token, info).await?;
    Ok(client)
}

/// No engine listens: no token was written, or its socket is gone.
fn is_absent(error: &ClientError) -> bool {
    matches!(error, ClientError::Io(error) if matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    ))
}

/// Starts `bitwired` beside this program, else the one on the path, on
/// `location`'s folders, and leaves it running.
fn launch(location: &Location) -> io::Result<()> {
    let name = format!("bitwired{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()?.with_file_name(&name);
    let mut engine = Command::new(if beside.is_file() { beside } else { name.into() });
    engine
        .arg("--data-dir")
        .arg(&location.data)
        .arg("--config-dir")
        .arg(&location.config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
