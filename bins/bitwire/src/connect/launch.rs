//! Starting `bitwired` for a data folder and watching whether it ended.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::location::Location;
use bw_rpc_client::start::{Launcher, Parent, Started};

/// Starts an engine for a location.
#[allow(async_fn_in_trait, reason = "only this crate and its tests implement it")]
pub trait Launch {
    async fn launch(&self, location: &Location) -> io::Result<Box<dyn Launched>>;
}

/// An engine this run started.
pub trait Launched {
    /// How it ended, once it has; `None` while it runs.
    fn exited(&mut self) -> io::Result<Option<Exited>>;
}

/// How an engine ended: its exit status and what it said on stderr.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exited {
    pub code: Option<i32>,
    pub said: String,
}

/// `bitwired` as a process of its own that outlives this one.
pub struct Process {
    program: PathBuf,
}

impl Process {
    /// `bitwired` beside this program, else the one on the path.
    pub fn beside_this_program() -> Self {
        let name = format!("bitwired{}", std::env::consts::EXE_SUFFIX);
        let beside = std::env::current_exe().map(|exe| exe.with_file_name(&name));
        let program = beside
            .ok()
            .filter(|path| path.is_file())
            .unwrap_or_else(|| name.into());
        Self { program }
    }

    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// Starts the engine on `location`'s folders, detached from this
    /// terminal, with what it says on stderr kept.
    pub fn spawn(&self, location: &Location) -> io::Result<Engine> {
        let launcher = Launcher {
            program: &self.program,
            data: &location.data,
            config: &location.config,
            parent: Parent::Terminal,
        };
        Ok(Engine {
            started: launcher.spawn()?,
            ended: None,
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }
}

impl Launch for Process {
    async fn launch(&self, location: &Location) -> io::Result<Box<dyn Launched>> {
        let engine = self
            .spawn(location)
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", self.program.display())))?;
        Ok(Box::new(engine))
    }
}

/// A started `bitwired`.
pub struct Engine {
    started: Started,
    ended: Option<Exited>,
}

impl Engine {
    pub fn id(&self) -> u32 {
        self.started.id()
    }

    /// Waits for it to end.
    pub fn wait(&mut self) -> io::Result<Exited> {
        if let Some(ended) = &self.ended {
            return Ok(ended.clone());
        }
        let status = self.started.wait()?;
        Ok(self.ended(status.code()))
    }

    pub fn kill(&mut self) -> io::Result<()> {
        self.started.kill()
    }

    fn ended(&mut self, code: Option<i32>) -> Exited {
        let ended = Exited {
            code,
            said: self.started.said(),
        };
        self.ended = Some(ended.clone());
        ended
    }
}

impl Launched for Engine {
    fn exited(&mut self) -> io::Result<Option<Exited>> {
        if let Some(ended) = &self.ended {
            return Ok(Some(ended.clone()));
        }
        let status = self.started.try_wait()?;
        Ok(status.map(|status| self.ended(status.code())))
    }
}
