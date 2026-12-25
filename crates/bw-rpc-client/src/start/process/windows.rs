//! The engine started with `CreateProcessW` and a handle list
//! (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`): it inherits its three standard
//! handles and nothing else. Without the list a child inherits every
//! inheritable handle of this process, such as a fourth pipe a parent
//! like Node gave the client, which would then not end while the engine
//! runs; std's `Command` sets no list. It is detached whatever started
//! it: no console, a process group of its own, and out of the client's
//! job object where the job allows it.
#![allow(
    unsafe_code,
    reason = "process creation and its attribute list have no safe wrapper"
)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CreateProcessW, DETACHED_PROCESS,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

use super::Launcher;
use super::breakaway::{Job, out_of_job_where_allowed};
use super::quote::command_line;

/// Said once on stderr when the client's job keeps the engine.
const KEPT_IN_JOB: &str =
    "bitwire: this program's job object does not let the engine leave it; the engine ends when the job does";

pub(super) struct Process {
    handle: OwnedHandle,
    id: u32,
}

/// The three handles the engine inherits, inheritable until it is started.
struct Standard {
    input: OwnedHandle,
    output: OwnedHandle,
    error: OwnedHandle,
}

impl Standard {
    fn raw(&self) -> [HANDLE; 3] {
        [&self.input, &self.output, &self.error].map(AsRawHandle::as_raw_handle)
    }
}

pub(super) fn spawn(launcher: &Launcher<'_>) -> io::Result<(Process, File)> {
    let program = resolved(launcher.program)?;
    let (said, error) = pipe()?;
    let standard = Standard {
        input: inheritable(File::open("NUL")?.into())?,
        output: inheritable(OpenOptions::new().write(true).open("NUL")?.into())?,
        error: inheritable(error)?,
    };
    let handles = standard.raw();
    let list = HandleList::new(&handles)?;
    let startup = startup(&handles, &list);
    let (created, job) = out_of_job_where_allowed(|job| create(launcher, &program, &startup, job))?;
    if job == Job::Kept {
        say_kept_in_job();
    }
    drop(standard);
    // SAFETY: CreateProcessW returned both handles, owned by this process.
    let (handle, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(created.hProcess),
            OwnedHandle::from_raw_handle(created.hThread),
        )
    };
    drop(thread);
    let process = Process {
        handle,
        id: created.dwProcessId,
    };
    Ok((process, File::from(said)))
}

fn create(
    launcher: &Launcher<'_>,
    program: &Path,
    startup: &STARTUPINFOEXW,
    job: Job,
) -> io::Result<PROCESS_INFORMATION> {
    let arguments = launcher.arguments().map(wide);
    let arguments = arguments.each_ref().map(Vec::as_slice);
    let mut line = command_line(&wide(program.as_os_str()), &arguments)?;
    line.push(0);
    let (application, directory) = (
        nul_ended(program.as_os_str())?,
        nul_ended(std::env::temp_dir().as_os_str())?,
    );
    let flags = creation_flags(job);
    let mut created = PROCESS_INFORMATION::default();
    // SAFETY: every string is NUL-ended and outlives the call, the command
    // line is writable, and the list names handles that are open.
    let is_created = unsafe {
        CreateProcessW(
            application.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            flags,
            null(),
            directory.as_ptr(),
            &raw const startup.StartupInfo,
            &raw mut created,
        )
    };
    if is_created == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(created)
}

fn startup(handles: &[HANDLE; 3], list: &HandleList<'_>) -> STARTUPINFOEXW {
    STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: u32::try_from(size_of::<STARTUPINFOEXW>()).expect("a small struct"),
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: handles[0],
            hStdOutput: handles[1],
            hStdError: handles[2],
            ..STARTUPINFOW::default()
        },
        lpAttributeList: list.raw(),
    }
}

/// No console and a process group of its own, so closing the client's
/// console or its `Ctrl-C` does not reach it; out of the client's job when
/// it leaves it.
fn creation_flags(job: Job) -> u32 {
    let flags = EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    match job {
        Job::Left => flags | CREATE_BREAKAWAY_FROM_JOB,
        Job::Kept => flags,
    }
}

fn say_kept_in_job() {
    static SAID: Once = Once::new();
    SAID.call_once(|| {
        let _ = writeln!(io::stderr().lock(), "{KEPT_IN_JOB}");
    });
}

/// The program at its path, or a bare name found on the `PATH`, so the
/// working folder of the client is never searched.
fn resolved(program: &Path) -> io::Result<PathBuf> {
    if program
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
    {
        return Ok(program.to_owned());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|folder| folder.join(program))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found on the PATH"))
}

/// The engine's stderr: the end this process reads, and the end it writes.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).expect("a small struct"),
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 0,
    };
    let (mut read, mut write): (HANDLE, HANDLE) = (null_mut(), null_mut());
    // SAFETY: both pointers are writable, and the attributes outlive the call.
    if unsafe { CreatePipe(&raw mut read, &raw mut write, &raw const attributes, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreatePipe returned both ends, owned by this process.
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    })
}

fn inheritable(handle: OwnedHandle) -> io::Result<OwnedHandle> {
    // SAFETY: the handle is open while `handle` lives.
    let is_set =
        unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    if is_set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(handle)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().collect()
}

fn nul_ended(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide = wide(text);
    if wide.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a path holds no NUL"));
    }
    wide.push(0);
    Ok(wide)
}

/// An attribute list naming the only handles a child inherits; the
/// handles must stay open while it is used.
struct HandleList<'a> {
    /// `usize`s, so the list is aligned for the pointers it holds.
    buffer: Vec<usize>,
    handles: PhantomData<&'a [HANDLE; 3]>,
}

impl<'a> HandleList<'a> {
    fn new(handles: &'a [HANDLE; 3]) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: a null list only asks for the size one attribute needs;
        // that it fails for want of room is expected.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &raw mut size) };
        let mut buffer = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: the buffer holds at least `size` bytes.
        if unsafe { InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), 1, 0, &raw mut size) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let list = Self {
            buffer,
            handles: PhantomData,
        };
        let attribute = usize::try_from(PROC_THREAD_ATTRIBUTE_HANDLE_LIST).expect("fits");
        // SAFETY: the list is initialized, and the handles outlive it.
        let is_set = unsafe {
            UpdateProcThreadAttribute(
                list.raw(),
                0,
                attribute,
                handles.as_ptr().cast(),
                size_of_val(handles),
                null_mut(),
                null(),
            )
        };
        if is_set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(list)
    }

    fn raw(&self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buffer.as_ptr().cast_mut().cast()
    }
}

impl Drop for HandleList<'_> {
    fn drop(&mut self) {
        // SAFETY: initialized in `new`, and deleted once.
        unsafe { DeleteProcThreadAttributeList(self.raw()) };
    }
}

impl Process {
    pub(super) fn id(&self) -> u32 {
        self.id
    }

    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.wait_for(0)
    }

    pub(super) fn wait(&mut self) -> io::Result<ExitStatus> {
        let ended = self.wait_for(INFINITE)?;
        ended.ok_or_else(|| io::Error::other("the engine still runs after an endless wait"))
    }

    /// Ends it with 1, as std's `Child::kill` does, and collects its exit.
    pub(super) fn kill(&mut self) -> io::Result<()> {
        // SAFETY: the process handle is open while `self` lives.
        if unsafe { TerminateProcess(self.handle.as_raw_handle(), 1) } == 0 {
            let refused = io::Error::last_os_error();
            if self.try_wait()?.is_none() {
                return Err(refused);
            }
        }
        self.wait().map(drop)
    }

    fn wait_for(&self, milliseconds: u32) -> io::Result<Option<ExitStatus>> {
        let handle = self.handle.as_raw_handle();
        // SAFETY: the process handle is open while `self` lives.
        match unsafe { WaitForSingleObject(handle, milliseconds) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(io::Error::last_os_error()),
        }
        let mut code = 0;
        // SAFETY: as above, and `code` is writable.
        if unsafe { GetExitCodeProcess(handle, &raw mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(ExitStatus::from_raw(code)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_has_no_console_and_a_group_of_its_own() {
        for job in [Job::Left, Job::Kept] {
            let flags = creation_flags(job);

            assert_eq!(flags & DETACHED_PROCESS, DETACHED_PROCESS, "{job:?}");
            assert_eq!(
                flags & CREATE_NEW_PROCESS_GROUP,
                CREATE_NEW_PROCESS_GROUP,
                "{job:?}"
            );
        }
    }

    #[test]
    fn only_an_engine_that_leaves_the_job_asks_to_break_away() {
        assert_ne!(creation_flags(Job::Left) & CREATE_BREAKAWAY_FROM_JOB, 0);
        assert_eq!(creation_flags(Job::Kept) & CREATE_BREAKAWAY_FROM_JOB, 0);
    }
}
