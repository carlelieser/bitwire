//! The engine as a child process, started with `std::process`.

use std::io;
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};

use super::{Launcher, Parent, inherit};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) struct Process(Child);

pub(super) fn spawn(launcher: &Launcher<'_>) -> io::Result<(Process, ChildStderr)> {
    let mut command = Command::new(launcher.program);
    command
        .args(launcher.arguments())
        .current_dir(launcher.data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(match launcher.parent {
            Parent::Terminal => DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            Parent::App => CREATE_NO_WINDOW,
        });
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
