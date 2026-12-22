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
    let other = folder.dir.path().join("other.bwpart");
    std::fs::write(&other, "other").expect("other part");
    write(&folder.target, &other).expect("claim");
    assert_eq!(
        storage.exists(&target).await,
        Ok(true),
        "a live claim did not hold the name"
    );

    std::fs::remove_file(&other).expect("remove part");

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

#[test]
fn a_names_own_part_claimed_or_linked_there_leaves_it_free() {
    let claimed = folder();
    write(&claimed.target, &claimed.part).expect("claim");
    let linked = folder();
    std::fs::hard_link(&linked.part, &linked.target).expect("link");

    assert!(
        !is_held(&claimed.target).expect("check"),
        "its own claim held the name"
    );
    assert!(
        !is_held(&linked.target).expect("check"),
        "its own bytes held the name"
    );
}

#[test]
fn an_interrupted_link_is_finished_by_the_next_finalize() {
    for mover in MOVERS {
        let folder = folder();
        std::fs::hard_link(&folder.part, &folder.target).expect("link");

        let placed = mover.place(&folder.part, &folder.target, ConflictPolicy::Fail);

        assert_eq!(placed.ok(), Some(folder.target.clone()), "{mover:?}");
        assert_eq!(read(&folder.target), "part", "{mover:?}");
        assert!(!folder.part.exists(), "{mover:?} left the part behind");
    }
}
