use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use tempfile::TempDir;

use super::*;

const FLOCK: &str = "pos:\t0\nflags:\t02100002\nmnt_id:\t31\nino:\t131\n\
                     lock:\t1: FLOCK  ADVISORY  WRITE 4242 08:02:131 0 EOF\n";
const POSIX: &str = "pos:\t0\nflags:\t02100002\nmnt_id:\t31\nino:\t131\n\
                     lock:\t1: POSIX  ADVISORY  WRITE 4242 08:02:131 0 EOF\n";
const UNLOCKED: &str = "pos:\t0\nflags:\t02100002\nmnt_id:\t31\nino:\t131\n";

/// A `/proc` made of plain folders, whose descriptors link to real files.
struct Proc {
    root: TempDir,
    lock: PathBuf,
    other: PathBuf,
}

impl Proc {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        let (lock, other) = (root.path().join("engine.lock"), root.path().join("other"));
        fs::write(&lock, b"").expect("lock file");
        fs::write(&other, b"").expect("other file");
        fs::create_dir(root.path().join("proc")).expect("proc");
        Self { root, lock, other }
    }

    fn path(&self) -> PathBuf {
        self.root.path().join("proc")
    }

    /// Process `pid` with descriptor 3 open on `target`, described by `info`.
    fn process(&self, pid: &str, target: &Path, info: Option<&str>) -> &Self {
        let process = self.path().join(pid);
        fs::create_dir_all(process.join("fd")).expect("fd");
        fs::create_dir_all(process.join("fdinfo")).expect("fdinfo");
        symlink(target, process.join("fd/3")).expect("descriptor");
        if let Some(info) = info {
            fs::write(process.join("fdinfo/3"), info).expect("fdinfo");
        }
        self
    }

    fn lockers(&self) -> Vec<u32> {
        let file = fs::metadata(&self.lock).expect("lock file");
        let mut pids = lockers(&self.path(), &file).expect("lockers");
        pids.sort_unstable();
        pids
    }
}

#[test]
fn a_descriptor_whose_fdinfo_lists_a_flock_holds_the_lock() {
    let proc = Proc::new();
    proc.process("100", &proc.lock, Some(FLOCK));

    assert_eq!(proc.lockers(), [100]);
}

#[test]
fn a_process_that_only_has_the_file_open_is_not_a_holder() {
    let proc = Proc::new();
    proc.process("100", &proc.lock, Some(UNLOCKED));

    assert_eq!(proc.lockers(), [] as [u32; 0]);
}

#[test]
fn locks_on_other_files_and_other_kinds_of_lock_are_ignored() {
    let proc = Proc::new();
    proc.process("100", &proc.other, Some(FLOCK))
        .process("200", &proc.lock, Some(POSIX))
        .process("300", &proc.lock, Some(FLOCK));

    assert_eq!(proc.lockers(), [300]);
}

#[test]
fn entries_that_vanished_or_make_no_sense_are_skipped_without_missing_the_holder() {
    let proc = Proc::new();
    let gone = proc.root.path().join("gone");
    proc.process("self", &proc.lock, Some(FLOCK))
        .process("100", &gone, Some(FLOCK))
        .process("200", &proc.lock, None)
        .process("300", &proc.lock, Some("lock:\nlock:\t1:\nlock:\tFLOCK\n"))
        .process("400", &proc.lock, Some(FLOCK));
    // Listed, then gone before its descriptors were read.
    fs::create_dir(proc.path().join("500")).expect("ended process");
    fs::write(proc.path().join("600"), b"").expect("not a folder");

    assert_eq!(proc.lockers(), [400]);
}

#[test]
#[ignore = "run by the test below as a process of its own"]
fn lock_holder() {
    let Some(lock) = std::env::var_os("BITWIRE_TEST_LOCK") else {
        return;
    };
    let file = fs::File::create(lock).expect("lock file");
    file.try_lock().expect("lock");
    eprintln!("locked");
    std::io::stdin().read_to_end(&mut Vec::new()).expect("input");
}

#[test]
fn a_lock_held_by_another_process_is_found_in_one_lookup() {
    let dir = tempfile::tempdir().expect("temp dir");
    let lock = dir.path().join("engine.lock");
    let exe = std::env::current_exe().expect("this test binary");
    let (_, module) = module_path!().split_once("::").expect("a module path");
    let mut child = Command::new(&exe)
        .args(["--exact", &format!("{module}::lock_holder")])
        .args(["--ignored", "--nocapture"])
        .env("BITWIRE_TEST_LOCK", &lock)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let said = BufReader::new(child.stderr.take().expect("stderr"));
    let mut lines = said.lines().map(|line| line.expect("the holder's output"));
    assert!(lines.any(|line| line == "locked"), "the holder never locked");

    let holders = find(&lock, &exe).expect("find");

    let pids: Vec<u32> = holders.iter().map(Holder::pid).collect();
    child.kill().expect("kill");
    child.wait().expect("reap");
    assert_eq!(pids, [child.id()]);
}
