//! The engine as a child process, started with `std::process`.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};

use super::{Launcher, Parent, inherit};

pub(super) struct Process(Child);

pub(super) fn spawn(launcher: &Launcher<'_>) -> io::Result<(Process, ChildStderr)> {
    let mut command = Command::new(launcher.program);
    command
        .args(launcher.arguments())
        .current_dir(launcher.data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if launcher.parent == Parent::Terminal {
        command.process_group(0);
    }
    inherit::standard_streams_only(&mut command)?;
    let mut child = command.spawn()?;
    let stderr = child.stderr.take().expect("stderr is piped");
    Ok((Process(child), stderr))
}

impl Process {
    pub(super) fn id(&self) -> u32 {
        self.0.id()
    }

    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.try_wait()
    }

    pub(super) fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.wait()
    }

    pub(super) fn kill(&mut self) -> io::Result<()> {
        self.0.kill()?;
        self.0.wait().map(drop)
    }
}
