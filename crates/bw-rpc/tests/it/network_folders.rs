//! A download folder on another machine (#511): the person's own window
//! or the CLI may choose one, and `fs.freeSpace` never measures one, so
//! nothing opens it to answer.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bw_core::ports::{DriveKind, DriveLetter, DrivesPort};
use bw_testkit::fakes::{FakeDrives, MemoryStorage};
use serde_json::json;

use crate::support::{Peer, Setup, URL};

/// A share's folder, as an absolute path on every system.
const SHARE: &str = "//nas/share/Downloads";

/// Every drive local, counting each time it is asked about one.
#[derive(Default)]
struct CountedDrives {
    asked: AtomicUsize,
}

impl DrivesPort for CountedDrives {
    fn kind(&self, _drive: DriveLetter) -> DriveKind {
        self.asked.fetch_add(1, Ordering::SeqCst);
        DriveKind::Local
    }
}

#[tokio::test(start_paused = true)]
async fn free_space_of_a_share_is_unknown_and_neither_the_volume_nor_a_drive_is_asked() {
    let shares = [SHARE, r"\\nas\share\Downloads"];
    let mut storage = MemoryStorage::default();
    for share in shares {
        storage = storage.with_free_space(share, "Share", 5);
    }
    let drives = Arc::new(CountedDrives::default());
    let setup = Setup {
        drives: Some(drives.clone()),
        ..Setup::default()
    };
    let mut peer = Peer::ready_in(storage, setup).await;

    for share in shares {
        let space = peer.ok("fs.freeSpace", json!({ "directory": share })).await;

        assert_eq!(
            space,
            json!({ "freeBytes": null, "reason": "networkPath" }),
            "{share}"
        );
    }
    assert_eq!(drives.asked.load(Ordering::SeqCst), 0, "no drive was asked about");
}

#[tokio::test(start_paused = true)]
async fn free_space_on_a_mapped_network_drive_is_unknown() {
    let folder = r"Z:\Downloads";
    let storage = MemoryStorage::default().with_free_space(folder, "Share", 5);
    let setup = Setup {
        drives: Some(Arc::new(FakeDrives::default().with('Z', DriveKind::Remote))),
        ..Setup::default()
    };
    let mut peer = Peer::ready_in(storage, setup).await;

    let space = peer.ok("fs.freeSpace", json!({ "directory": folder })).await;

    assert_eq!(space, json!({ "freeBytes": null, "reason": "networkPath" }));
}

#[tokio::test(start_paused = true)]
async fn the_apps_own_window_may_add_into_a_folder_on_a_nas() {
    let mut peer = Peer::ready().await;

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "directory": SHARE } }),
        )
        .await;

    let id = added["ids"][0].as_str().expect("a job");
    let job = peer.ok("job.get", json!({ "id": id })).await;
    assert_eq!(job["directory"], SHARE);
}
