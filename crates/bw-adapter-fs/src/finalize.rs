use std::io;
use std::path::{Path, PathBuf};

use bw_core::path::{ConflictPolicy, numbered};

use crate::claim::{self, Holder};
use crate::noreplace::Mover;

impl Mover {
    /// Never moves over a file, under any policy.
    pub(crate) fn place(self, part: &Path, target: &Path, policy: ConflictPolicy) -> io::Result<PathBuf> {
        match self.move_to(part, target) {
            Err(error) if is_taken(&error) && policy == ConflictPolicy::Rename => {
                self.rename_numbered(part, target)
            }
            outcome => outcome.map(|()| target.to_owned()),
        }
    }

    fn rename_numbered(self, part: &Path, target: &Path) -> io::Result<PathBuf> {
        for n in 1.. {
            let candidate = numbered(target, n);
            match self.move_to(part, &candidate) {
                Err(error) if is_taken(&error) => continue,
                outcome => return outcome.map(|()| candidate),
            }
        }
        unreachable!("the numbered names are unbounded")
    }

    /// A claim an interrupted finalize of `part` left is taken over, and a
    /// claim whose part is gone is cleared first.
    fn move_to(self, part: &Path, candidate: &Path) -> io::Result<()> {
        let taken = match self.move_if_free(part, candidate) {
            Err(error) if is_taken(&error) => error,
            outcome => return outcome,
        };
        match claim::holder(candidate, part)? {
            Holder::This => std::fs::rename(part, candidate),
            Holder::Linked => std::fs::remove_file(part),
            Holder::Nobody => {
                remove_if_present(candidate)?;
                self.move_if_free(part, candidate)
            }
            Holder::Other => Err(taken),
        }
    }
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn is_taken(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::AlreadyExists
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noreplace::MOVERS;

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

            for policy in [
                ConflictPolicy::Fail,
                ConflictPolicy::Skip,
                ConflictPolicy::Overwrite,
            ] {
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

    // Only the linked mover: on a volume without hard links its `link`
    // failure must select the claim path. Passes on a hard-link-capable
    // volume too, so CI runs this only on vfat, exFAT and FAT.
    #[test]
    fn a_linked_move_on_a_volume_without_hard_links_uses_a_claim() {
        let dir = tempfile::tempdir().expect("temp dir");
        let part = file(dir.path(), "a.bwpart", "part");
        let target = dir.path().join("a.iso");

        let placed = Mover::Linked
            .place(&part, &target, ConflictPolicy::Fail)
            .expect("linked place");

        assert_eq!(placed, target);
        assert_eq!(read(&target), "part");
        assert!(!part.exists(), "the part was left behind");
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
