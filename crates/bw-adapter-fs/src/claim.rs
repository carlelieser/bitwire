//! Holding a final name with a placeholder file, for volumes with neither a
//! no-replace rename nor hard links (ARCHITECTURE §7.5).
//!
//! A claim is created only where the name is free and records the part file
//! it holds the name for, so an interrupted finalize can be told apart from
//! a file someone else made.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const TAG: &[u8] = b"bitwire finalize claim\n";
const MAX_CLAIM_BYTES: u64 = 1024;

/// What holds a name that is taken.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// A file that is not a claim, or the claim of another part that exists.
    Other,
    /// A claim for this part, left by a finalize that did not finish.
    This,
    /// A claim whose part is gone: the finalize behind it is over.
    Nobody,
}

/// Claims `to` for `part` if `to` is free, then renames `part` over the
/// claim.
pub(crate) fn move_over(part: &Path, to: &Path) -> io::Result<()> {
    write(to, part)?;
    std::fs::rename(part, to)
}

/// Creates the claim on `to` for `part`, failing with `AlreadyExists` when
/// `to` is taken.
pub(crate) fn write(to: &Path, part: &Path) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(to)?;
    file.write_all(&contents(part))?;
    file.sync_data()
}

/// What holds the taken name `path`, from the view of `part`.
pub(crate) fn holder(path: &Path, part: &Path) -> io::Result<Holder> {
    match claimed_for(path)? {
        Some(holder) if holder == part => Ok(Holder::This),
        Some(_) if is_orphaned(path)? => Ok(Holder::Nobody),
        _ => Ok(Holder::Other),
    }
}

/// Whether a file holds `path`; a claim whose part is gone does not.
pub(crate) fn is_held(path: &Path) -> io::Result<bool> {
    Ok(path.try_exists()? && !is_orphaned(path)?)
}

/// Whether `path` is a claim whose part is gone. The claim is read again
/// after the check, so a part renamed over it meanwhile is not mistaken for
/// a missing one.
fn is_orphaned(path: &Path) -> io::Result<bool> {
    let Some(part) = claimed_for(path)? else {
        return Ok(false);
    };
    if part.try_exists()? {
        return Ok(false);
    }
    Ok(claimed_for(path)?.as_ref() == Some(&part))
}

/// The part that `path` is a claim for, or `None` when it is no claim.
fn claimed_for(path: &Path) -> io::Result<Option<PathBuf>> {
    let metadata = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        metadata => metadata?,
    };
    if !metadata.is_file() || metadata.len() > MAX_CLAIM_BYTES {
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        bytes => bytes?,
    };
    Ok(part_named(path, &bytes))
}

fn part_named(path: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let name = std::str::from_utf8(bytes.strip_prefix(TAG)?).ok()?;
    let is_bare_name = Path::new(name).file_name().is_some_and(|bare| bare == name);
    is_bare_name.then(|| path.with_file_name(name))
}

fn contents(part: &Path) -> Vec<u8> {
    let name = part.file_name().unwrap_or_default().to_string_lossy();
    [TAG, name.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    use bw_core::path::ConflictPolicy;

    use super::*;
    use crate::noreplace::MOVERS;

    struct Folder {
        dir: tempfile::TempDir,
        part: PathBuf,
        target: PathBuf,
    }

    fn folder() -> Folder {
        let dir = tempfile::tempdir().expect("temp dir");
        let part = dir.path().join("a.iso.bwpart");
        std::fs::write(&part, "part").expect("part");
        let target = dir.path().join("a.iso");
        Folder { dir, part, target }
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).expect("read")
    }

    #[test]
    fn an_interrupted_finalize_is_finished_by_the_next() {
        for mover in MOVERS {
            let folder = folder();
            write(&folder.target, &folder.part).expect("claim");

            let placed = mover.place(&folder.part, &folder.target, ConflictPolicy::Fail);

            assert_eq!(
                placed.ok(),
                Some(folder.target.clone()),
                "{mover:?} numbered around its claim"
            );
            assert_eq!(read(&folder.target), "part", "{mover:?} kept the claim");
        }
    }

    #[test]
    fn a_claim_whose_part_is_gone_frees_the_name() {
        for mover in MOVERS {
            let folder = folder();
            write(&folder.target, &folder.dir.path().join("gone.bwpart")).expect("claim");
            assert!(
                !is_held(&folder.target).expect("check"),
                "an orphaned claim held the name"
            );

            let placed = mover.place(&folder.part, &folder.target, ConflictPolicy::Fail);

            assert_eq!(
                placed.ok(),
                Some(folder.target.clone()),
                "{mover:?} kept an orphaned claim"
            );
            assert_eq!(read(&folder.target), "part");
        }
    }

    #[test]
    fn a_claim_of_another_live_part_is_never_replaced() {
        for mover in MOVERS {
            let folder = folder();
            let other = folder.dir.path().join("other.bwpart");
            std::fs::write(&other, "other").expect("other part");
            write(&folder.target, &other).expect("claim");
            let claimed = std::fs::read(&folder.target).expect("read claim");
            assert!(
                is_held(&folder.target).expect("check"),
                "a live claim did not hold the name"
            );

            let error = mover
                .place(&folder.part, &folder.target, ConflictPolicy::Fail)
                .expect_err("place onto another part's claim");

            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{mover:?}");
            assert_eq!(std::fs::read(&folder.target).expect("read"), claimed, "{mover:?}");
        }
    }

    #[tokio::test]
    async fn only_a_live_claim_holds_its_name() {
        use bw_core::path::TargetPath;
        use bw_core::ports::StoragePort;

        let folder = folder();
        let target = TargetPath::new(folder.target.clone()).expect("absolute");
        let storage = crate::FsStorage::new();
        write(&folder.target, &folder.part).expect("claim");
        assert_eq!(
            storage.exists(&target).await,
            Ok(true),
            "a live claim did not hold the name"
        );

        std::fs::remove_file(&folder.part).expect("remove part");

        assert_eq!(
            storage.exists(&target).await,
            Ok(false),
            "an orphaned claim held the name"
        );
    }

    #[tokio::test]
    async fn a_part_moves_onto_an_orphaned_claim() {
        use bw_core::path::TargetPath;
        use bw_core::ports::StoragePort;

        let folder = folder();
        let to = folder.dir.path().join("b.iso");
        write(&to, &folder.dir.path().join("gone.bwpart")).expect("claim");
        let from = TargetPath::new(folder.target.clone()).expect("absolute");
        let to = TargetPath::new(to).expect("absolute");

        let moved = crate::FsStorage::new().relocate(&from, &to).await;

        assert_eq!(moved, Ok(()), "an orphaned claim blocked the move");
    }

    #[test]
    fn a_claim_is_made_only_on_a_free_name() {
        let folder = folder();
        std::fs::write(&folder.target, "theirs").expect("theirs");

        let error = move_over(&folder.part, &folder.target).expect_err("claim a taken name");

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(read(&folder.target), "theirs");
        assert_eq!(read(&folder.part), "part");
    }
}
