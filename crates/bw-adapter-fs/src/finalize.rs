//! Moving a finished part file to its final path without clobbering
//! (ARCHITECTURE §7.5).

use std::io;
use std::path::{Path, PathBuf};

use bw_core::path::{ConflictPolicy, numbered};

use crate::noreplace::Mover;

/// Moves `part` to `target`, or under `Rename` to the first free numbered
/// name beside it. Returns where the file ended up.
pub(crate) fn place(part: &Path, target: &Path, policy: ConflictPolicy) -> io::Result<PathBuf> {
    Mover::Native.place(part, target, policy)
}

impl Mover {
    fn place(self, part: &Path, target: &Path, policy: ConflictPolicy) -> io::Result<PathBuf> {
        if policy == ConflictPolicy::Overwrite {
            std::fs::rename(part, target)?;
            return Ok(target.to_owned());
        }
        match self.move_if_free(part, target) {
            Err(error) if is_taken(&error) && policy == ConflictPolicy::Rename => {
                self.rename_numbered(part, target)
            }
            outcome => outcome.map(|()| target.to_owned()),
        }
    }

    fn rename_numbered(self, part: &Path, target: &Path) -> io::Result<PathBuf> {
        for n in 1.. {
            let candidate = numbered(target, n);
            match self.move_if_free(part, &candidate) {
                Err(error) if is_taken(&error) => continue,
                outcome => return outcome.map(|()| candidate),
            }
        }
        unreachable!("the numbered names are unbounded")
    }
}

fn is_taken(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::AlreadyExists
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVERS: [Mover; 2] = [Mover::Native, Mover::Linked];

    fn file(dir: &Path, name: &str, data: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, data).expect("write fixture");
        path
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).expect("read fixture")
    }

    #[test]
    fn a_free_target_takes_the_part() {
        for mover in MOVERS {
            let dir = tempfile::tempdir().expect("temp dir");
            let part = file(dir.path(), "a.bwpart", "part");
            let target = dir.path().join("a.iso");

            let placed = mover.place(&part, &target, ConflictPolicy::Fail).expect("place");

            assert_eq!(placed, target, "{mover:?} did not use the free target");
            assert_eq!(read(&target), "part", "{mover:?} moved other bytes");
            assert!(!part.exists(), "{mover:?} left the part behind");
        }
    }

    #[test]
    fn a_taken_target_is_never_replaced() {
        for mover in MOVERS {
            let dir = tempfile::tempdir().expect("temp dir");
            let part = file(dir.path(), "a.bwpart", "part");
            let target = file(dir.path(), "a.iso", "theirs");

            for policy in [ConflictPolicy::Fail, ConflictPolicy::Skip] {
                let error = mover
                    .place(&part, &target, policy)
                    .expect_err("place onto a taken name");
                assert_eq!(
                    error.kind(),
                    io::ErrorKind::AlreadyExists,
                    "{mover:?} under {policy:?}"
                );
            }

            assert_eq!(
                read(&target),
                "theirs",
                "{mover:?} replaced a file it did not make"
            );
            assert_eq!(read(&part), "part", "{mover:?} lost the part");
        }
    }

    #[test]
    fn rename_takes_the_first_free_number() {
        for mover in MOVERS {
            let dir = tempfile::tempdir().expect("temp dir");
            let part = file(dir.path(), "a.bwpart", "part");
            let target = file(dir.path(), "a.iso", "theirs");
            file(dir.path(), "a (2).iso", "theirs too");

            let placed = mover
                .place(&part, &target, ConflictPolicy::Rename)
                .expect("place");

            assert_eq!(placed, numbered(&target, 1), "{mover:?} skipped a free name");
            assert_eq!(read(&placed), "part");
            assert_eq!(
                read(&numbered(&target, 2)),
                "theirs too",
                "{mover:?} replaced a file"
            );
        }
    }
}
