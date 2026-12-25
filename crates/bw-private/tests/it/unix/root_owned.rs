//! A settings file root owns, read by another user (#591). Only root can
//! make one, so these run with `--ignored` as root, on QA's guest, and read
//! the file as `nobody` once it is made; without root, bw-engine's
//! `settings_file` tests hold the rule through the reported owner.

use std::fs;
use std::os::unix::fs::{PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bw_private::{ConfigFolder, ConfigPart, ConfigState, ensure_config_private};
use nix::unistd::{Uid, geteuid, seteuid};

use super::mode;

const ROOT: u32 = 0;
const NOBODY: u32 = 65_534;
/// Another account than `nobody`, `daemon` on Linux and macOS.
const DAEMON: u32 = 1;

/// The effective uid is the process's, so one lock holds it across threads.
static EUID: Mutex<()> = Mutex::new(());

/// Acting as `nobody` until dropped, then as root again.
struct AsNobody {
    _held: MutexGuard<'static, ()>,
}

impl Drop for AsNobody {
    fn drop(&mut self) {
        seteuid(Uid::from_raw(ROOT)).expect("act as root again");
    }
}

/// A `config.toml` of `mode` that `owner` owns, in a folder `nobody` may
/// pass through, and the process acting as `nobody`.
fn settings_of(owner: u32, mode: u32) -> (tempfile::TempDir, PathBuf, AsNobody) {
    let held = EUID.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(geteuid().is_root(), "run as root: no file of root's can be had");
    let dir = tempfile::tempdir().expect("temp dir");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).expect("open the folder");
    let file = dir.path().join("config.toml");
    fs::write(&file, "").expect("the settings file");
    fs::set_permissions(&file, fs::Permissions::from_mode(mode)).expect("its mode");
    chown(&file, Some(owner), Some(owner)).expect("give it away");
    seteuid(Uid::from_raw(NOBODY)).expect("act as nobody");
    (dir, file, AsNobody { _held: held })
}

fn state_of(file: &Path) -> Result<ConfigState, ConfigPart> {
    ensure_config_private(file, ConfigFolder::Shared)
}

#[test]
#[ignore = "root: QA guest"]
fn a_settings_file_root_owns_that_others_may_read_is_read_with_a_warning_and_left() {
    let (_dir, file, _nobody) = settings_of(ROOT, 0o644);

    assert_eq!(state_of(&file), Ok(ConfigState::NotPrivate { reason: None }));
    assert_eq!(mode(&file), 0o644);
}

#[test]
#[ignore = "root: QA guest"]
fn a_settings_file_root_owns_that_others_may_write_is_refused() {
    let (_dir, file, _nobody) = settings_of(ROOT, 0o666);

    assert_eq!(state_of(&file), Err(ConfigPart::File));
}

#[test]
#[ignore = "root: QA guest"]
fn a_settings_file_another_user_owns_is_refused_as_root() {
    let (_dir, file, _nobody) = settings_of(DAEMON, 0o644);

    assert_eq!(state_of(&file), Err(ConfigPart::File));
}

/// Passed, as nobody else may read it, and then unreadable to the user.
#[test]
#[ignore = "root: QA guest"]
fn a_settings_file_root_keeps_to_itself_passes_and_cannot_be_read() {
    let (_dir, file, _nobody) = settings_of(ROOT, 0o600);

    assert_eq!(state_of(&file), Ok(ConfigState::Private));
    let read = fs::read(&file).map_err(|error| error.kind());
    assert_eq!(read, Err(std::io::ErrorKind::PermissionDenied));
}
