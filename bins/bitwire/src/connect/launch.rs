//! Starting `bitwired` for a data folder and watching whether it ended.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::thread::JoinHandle;

use bw_core::location::Location;

/// What the engine says before it ends; more is read and dropped.
const KEPT: u64 = 8 * 1024;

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
        let mut command = Command::new(&self.program);
        command
            .arg("--data-dir")
            .arg(&location.data)
            .arg("--config-dir")
            .arg(&location.config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        detach(&mut command);
        let mut child = command.spawn()?;
        let said = child
            .stderr
            .take()
            .map(|stderr| std::thread::spawn(move || keep(stderr)));
        Ok(Engine {
            child,
            said,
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
    child: Child,
    said: Option<JoinHandle<io::Result<String>>>,
    ended: Option<Exited>,
}

impl Engine {
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Waits for it to end.
    pub fn wait(&mut self) -> io::Result<Exited> {
        if let Some(ended) = &self.ended {
            return Ok(ended.clone());
        }
        let status = self.child.wait()?;
        Ok(self.ended(status.code()))
    }

    pub fn kill(&mut self) -> io::Result<()> {
        self.child.kill()?;
        self.child.wait().map(drop)
    }

    fn ended(&mut self, code: Option<i32>) -> Exited {
        let said = self.said.take().and_then(|said| said.join().ok()?.ok());
        let ended = Exited {
            code,
            said: said.unwrap_or_default(),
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
        let status = self.child.try_wait()?;
        Ok(status.map(|status| self.ended(status.code())))
    }
}

/// Puts the engine in a process group of its own, so the `Ctrl-C` or
/// hang-up of the terminal this run was started from, which reach that
/// terminal's foreground group, do not reach it.
#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Starts the engine with no console and in a process group of its own,
/// so closing the console or its `Ctrl-C` do not reach it.
#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

/// Keeps reading after `KEPT`, so a chatty engine never blocks on a full pipe.
fn keep(mut stderr: ChildStderr) -> io::Result<String> {
    let mut kept = Vec::new();
    (&mut stderr).take(KEPT).read_to_end(&mut kept)?;
    io::copy(&mut stderr, &mut io::sink())?;
    Ok(String::from_utf8_lossy(&kept).into_owned())
}
