//! The system Trash, or Recycle Bin, takes a file and gives it back,
//! without touching the Trash of whoever runs the tests:
//!
//! - Linux: `XDG_DATA_HOME` points into a temp folder, where the Trash is.
//! - macOS: the file lives on a disk image, which has its own `.Trashes`.
//! - Windows: the Recycle Bin cannot be redirected, so the test runs only on
//!   CI, where the runner is thrown away.
//!
//! This binary holds one test, so nothing else reads the environment while
//! Linux sets it.

#![allow(
    unsafe_code,
    reason = "set_var races only with other threads; this binary has one test"
)]

#[cfg(target_os = "macos")]
mod support;

use std::path::{Path, PathBuf};

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::{StoragePort, Trashed};

const NAME: &str = "bitwire-trash-test.txt";

/// Where the file starts, and how to find it afterwards.
struct Sandbox {
    folder: PathBuf,
    #[cfg(target_os = "linux")]
    trash: PathBuf,
    #[cfg(target_os = "macos")]
    volume: support::Volume,
    #[cfg(not(target_os = "macos"))]
    _root: tempfile::TempDir,
}

#[cfg(target_os = "linux")]
impl Sandbox {
    fn new() -> Option<Self> {
        let root = tempfile::tempdir().expect("temp dir");
        let data = root.path().join("data");
        let folder = root.path().join("files");
        std::fs::create_dir_all(&folder).expect("folders");
        // SAFETY: see the module comment; no other thread reads the environment.
        unsafe { std::env::set_var("XDG_DATA_HOME", &data) };
        Some(Self {
            folder,
            trash: data.join("Trash"),
            _root: root,
        })
    }

    fn holds(&self, name: &str) -> bool {
        self.trash.join("files").join(name).exists()
            && self.trash.join("info").join(format!("{name}.trashinfo")).exists()
    }
}

#[cfg(target_os = "macos")]
impl Sandbox {
    fn new() -> Option<Self> {
        let volume = support::Volume::attach("APFS");
        let folder = volume.path().join("files");
        std::fs::create_dir(&folder).expect("folder on the volume");
        Some(Self { folder, volume })
    }

    /// `.Trashes` is write-only for others, so the folder is named, not listed.
    fn holds(&self, name: &str) -> bool {
        use std::os::unix::fs::MetadataExt;

        let owner = self.folder.metadata().expect("volume folder").uid();
        let bin = self.volume.path().join(".Trashes").join(owner.to_string());
        bin.join(name).exists()
    }
}

#[cfg(windows)]
impl Sandbox {
    fn new() -> Option<Self> {
        std::env::var_os("CI")?;
        let root = tempfile::tempdir().expect("temp dir");
        Some(Self {
            folder: root.path().to_owned(),
            _root: root,
        })
    }

    /// The Recycle Bin has no stable place to look; giving the file back
    /// shows it was there.
    fn holds(&self, _name: &str) -> bool {
        true
    }
}

#[test]
fn the_system_trash_takes_a_file_and_gives_it_back() {
    let Some(sandbox) = Sandbox::new() else {
        eprintln!("skipped: the Recycle Bin cannot be isolated outside CI");
        return;
    };
    let path = sandbox.folder.join(NAME);
    std::fs::write(&path, b"safe to delete").expect("write");

    let handle = trash(&path);
    assert!(!path.exists(), "the file is still where it was");
    assert!(sandbox.holds(NAME), "the file is not in the Trash");
    restore(&handle, &path);

    assert_eq!(std::fs::read(&path).expect("restored"), b"safe to delete");
    assert_eq!(
        std::fs::read_dir(&sandbox.folder).expect("folder").count(),
        1,
        "the restore left something behind"
    );
    #[cfg(not(windows))]
    assert!(!sandbox.holds(NAME), "the Trash still holds the file");
}

fn trash(path: &Path) -> String {
    let target = TargetPath::new(path.to_owned()).expect("absolute");
    match run(FsStorage::new().trash(&target)).expect("trash") {
        Trashed::Restorable(handle) => handle,
        Trashed::Final => panic!("the Trash did not say how to give the file back"),
    }
}

fn restore(handle: &str, path: &Path) {
    let target = TargetPath::new(path.to_owned()).expect("absolute");
    run(FsStorage::new().restore(handle, &target)).expect("restore");
}

fn run<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime")
        .block_on(work)
}
