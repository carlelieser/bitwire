//! Windows can't say who holds a byte-range lock, so the Restart Manager
//! lists the processes that have the file open, each with its start time.
//! One counts when its handle shows the same start time, so the id was not
//! reused, and it runs the engine binary, so a backup or antivirus scan that
//! has the file open is left alone.

#![allow(
    unsafe_code,
    reason = "the Restart Manager and process calls have no safe wrapper"
)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::iter;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME, WAIT_OBJECT_0, WIN32_ERROR};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RM_UNIQUE_PROCESS, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};

use super::Signal;

/// The exit code of an engine ended this way.
const TERMINATED: u32 = 1;

pub struct Holder {
    pid: u32,
    process: OwnedHandle,
}

impl Holder {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Both signals end the process: Windows has no request to exit.
    pub fn signal(&self, _signal: Signal) -> io::Result<()> {
        let handle = self.process.as_raw_handle();
        // SAFETY: the handle is open for as long as `self`.
        if unsafe { TerminateProcess(handle, TERMINATED) } != 0 || self.has_exited() {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }

    fn has_exited(&self) -> bool {
        // SAFETY: the handle is open for as long as `self`.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }
}

pub fn find(lock: &Path, engine: &Path) -> io::Result<Vec<Holder>> {
    let users = users_of(lock)?;
    Ok(users
        .iter()
        .filter_map(|user| open(user, engine.file_name()))
        .collect())
}

fn open(user: &RM_UNIQUE_PROCESS, engine: Option<&OsStr>) -> Option<Holder> {
    let pid = user.dwProcessId;
    let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: plain values; a null result means no handle.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: a handle just opened and owned by nothing else.
    let process = unsafe { OwnedHandle::from_raw_handle(handle) };
    let is_same = started(&process).is_some_and(|time| is_same_time(time, user.ProcessStartTime));
    let is_engine = pid == std::process::id() || image(&process).is_some_and(|path| is_named(&path, engine));
    (is_same && is_engine).then_some(Holder { pid, process })
}

fn is_named(path: &Path, engine: Option<&OsStr>) -> bool {
    let names = path.file_name().zip(engine);
    names.is_some_and(|(name, engine)| name.eq_ignore_ascii_case(engine))
}

fn started(process: &OwnedHandle) -> Option<FILETIME> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: four writable `FILETIME`s and an open handle.
    let is_read = unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) } != 0;
    is_read.then_some(times[0])
}

fn is_same_time(left: FILETIME, right: FILETIME) -> bool {
    (left.dwLowDateTime, left.dwHighDateTime) == (right.dwLowDateTime, right.dwHighDateTime)
}

fn image(process: &OwnedHandle) -> Option<PathBuf> {
    let mut path = vec![0u16; 32_768];
    let mut length = u32::try_from(path.len()).ok()?;
    // SAFETY: the buffer holds `length` characters.
    let is_read = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            path.as_mut_ptr(),
            &mut length,
        )
    } != 0;
    path.truncate(usize::try_from(length).ok()?);
    is_read.then(|| PathBuf::from(OsString::from_wide(&path)))
}

struct Session(u32);

impl Session {
    fn start() -> io::Result<Self> {
        let mut handle = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: the key buffer has the length the call requires.
        checked(unsafe { RmStartSession(&mut handle, 0, key.as_mut_ptr()) })?;
        Ok(Self(handle))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: a session this value started.
        unsafe { RmEndSession(self.0) };
    }
}

/// The processes that have `file` open.
fn users_of(file: &Path) -> io::Result<Vec<RM_UNIQUE_PROCESS>> {
    let session = Session::start()?;
    let name: Vec<u16> = file.as_os_str().encode_wide().chain(iter::once(0)).collect();
    let names = [name.as_ptr()];
    // SAFETY: one NUL-terminated path, alive until the call returns.
    checked(unsafe { RmRegisterResources(session.0, 1, names.as_ptr(), 0, ptr::null(), 0, ptr::null()) })?;
    let mut found: Vec<RM_PROCESS_INFO> = Vec::new();
    loop {
        let (mut needed, mut reasons) = (0, 0);
        let mut count = u32::try_from(found.len()).map_err(io::Error::other)?;
        // SAFETY: `found` holds `count` entries.
        let status = unsafe {
            RmGetList(
                session.0,
                &mut needed,
                &mut count,
                found.as_mut_ptr(),
                &mut reasons,
            )
        };
        if status != ERROR_MORE_DATA {
            checked(status)?;
            found.truncate(usize::try_from(count).map_err(io::Error::other)?);
            return Ok(found.iter().map(|user| user.Process).collect());
        }
        found = vec![RM_PROCESS_INFO::default(); usize::try_from(needed).map_err(io::Error::other)?];
    }
}

fn checked(status: WIN32_ERROR) -> io::Result<()> {
    match status {
        ERROR_SUCCESS => Ok(()),
        error => Err(io::Error::from_raw_os_error(
            i32::try_from(error).unwrap_or(i32::MAX),
        )),
    }
}
