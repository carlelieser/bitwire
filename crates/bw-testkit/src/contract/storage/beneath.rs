//! `prepare_beneath` and `create_part` open a part beneath a folder and
//! never through a link: a name that climbs out fails with `NotFound`, and
//! a link at a folder on the way or at the part's own name fails with
//! `PermissionDenied`, wherever it points, and leaves nothing outside and
//! nothing written through it (A-67). The folder itself may be a link
//! (A-70). A link at a folder's name is never removed as a folder (A-113).

use std::path::Path;

use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Beneath, Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

/// Where the cases run, and how they make links there.
pub struct Sandbox<'a> {
    /// An existing empty folder the parts open beneath.
    pub root: &'a Path,
    /// A folder outside `root`, which no case may reach.
    pub outside: &'a Path,
    /// Makes a link to a folder at its first path pointing to its second,
    /// which is read from the link's folder when relative.
    pub link_folder: &'a dyn Fn(&Path, &Path),
    /// Makes a link to a file the same way; `Err` says why the system
    /// would not, and the cases that need one report they were skipped.
    pub link_file: &'a dyn Fn(&Path, &Path) -> Result<(), String>,
}

/// Runs every case in `sandbox`.
pub async fn run(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    a_part_opens_beneath_its_folder(storage, sandbox.root).await;
    a_name_that_climbs_out_is_refused(storage, sandbox).await;
    a_link_out_of_the_folder_is_refused(storage, sandbox).await;
    a_link_that_stays_beneath_is_refused(storage, sandbox).await;
    a_folder_that_is_a_link_is_opened(storage, sandbox).await;
    match a_link_at_the_part_is_refused(storage, sandbox).await {
        Ok(()) => {}
        Err(reason) => eprintln!("skipped: the cases of a link at a part's name: {reason}"),
    }
}

async fn write_and_place(storage: &dyn StoragePort, file: &Beneath, data: &'static [u8]) {
    let part = storage
        .prepare_beneath(file, Some(data.len() as u64), Preallocate::Auto)
        .await
        .expect("prepare_beneath");
    storage
        .write_at(&part, 0, Bytes::from_static(data))
        .await
        .expect("write_at");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
}

async fn read_back(storage: &dyn StoragePort, root: &Path, placed: &str) -> Vec<u8> {
    let opened = storage.open_finished(root, placed).await;
    let opened = opened.unwrap_or_else(|error| panic!("{placed} is not beneath the folder: {error}"));
    let read = storage.read_at(&opened.handle, 0..opened.size).await;
    storage.close(opened.handle).await.expect("close");
    read.expect("read_at").to_vec()
}

async fn a_part_opens_beneath_its_folder(storage: &dyn StoragePort, root: &Path) {
    write_and_place(storage, &Beneath::new(root, "tree/deep/a.bin"), b"DEEP").await;

    assert_eq!(read_back(storage, root, "tree/deep/a.bin").await, b"DEEP");
}

/// Nothing is there, nor a part, at `name` in `folder`.
async fn assert_untouched(storage: &dyn StoragePort, folder: &Path, name: &str) {
    let file = TargetPath::new(folder.join(name)).expect("absolute");
    assert_eq!(storage.exists(&file).await, Ok(false), "{name} was made");
    let part = storage.part_size(&file).await.expect("part_size");
    assert_eq!(part, None, "a part of {name} was made");
}

/// What opening and creating the part of `placed` beneath `root` fail with.
async fn refusals(storage: &dyn StoragePort, root: &Path, placed: &str) -> [Option<StorageErrorKind>; 2] {
    let file = Beneath::new(root, placed);
    let opened = storage.prepare_beneath(&file, Some(4), Preallocate::Auto).await;
    let created = storage.create_part(&file, Bytes::from_static(b"HEAD")).await;
    [
        opened.err().map(|error| error.kind),
        created.err().map(|error| error.kind),
    ]
}

async fn a_name_that_climbs_out_is_refused(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    let absolute = sandbox.outside.join("climbed.bin");
    let names = [
        "../climbed.bin".to_owned(),
        "tree/../../climbed.bin".to_owned(),
        absolute.to_string_lossy().into_owned(),
        String::new(),
    ];
    for placed in names {
        let refused = refusals(storage, sandbox.root, &placed).await;

        let not_found = Some(StorageErrorKind::NotFound);
        assert_eq!(refused, [not_found, not_found], "{placed:?} opened");
    }
    assert_untouched(storage, sandbox.outside, "climbed.bin").await;
}

async fn a_link_out_of_the_folder_is_refused(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    (sandbox.link_folder)(&sandbox.root.join("away"), sandbox.outside);
    (sandbox.link_folder)(&sandbox.root.join("up"), Path::new(".."));
    let names = ["away/escaped.bin", "away/deeper/escaped.bin", "up/escaped.bin"];
    for placed in names {
        let refused = refusals(storage, sandbox.root, placed).await;

        let denied = Some(StorageErrorKind::PermissionDenied);
        assert_eq!(
            refused,
            [denied, denied],
            "{placed} opened through a link out of the folder"
        );
    }
    assert_untouched(storage, sandbox.outside, "escaped.bin").await;
    assert_untouched(storage, sandbox.outside, "deeper").await;

    let removed = storage.remove_dir_if_empty(&sandbox.root.join("away")).await;
    let denied = Err(StorageErrorKind::PermissionDenied);
    assert_eq!(
        removed.map_err(|error| error.kind),
        denied,
        "a link was taken for a folder"
    );
    let again = refusals(storage, sandbox.root, "away/escaped.bin").await;
    assert_eq!(
        again[0],
        Some(StorageErrorKind::PermissionDenied),
        "the link stays"
    );
}

async fn a_link_that_stays_beneath_is_refused(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    write_and_place(storage, &Beneath::new(sandbox.root, "real/first.bin"), b"ONE").await;
    (sandbox.link_folder)(&sandbox.root.join("alias"), Path::new("real"));
    (sandbox.link_folder)(&sandbox.root.join("real/again"), Path::new("."));

    for placed in ["alias/second.bin", "real/again/second.bin"] {
        let refused = refusals(storage, sandbox.root, placed).await;

        let denied = Some(StorageErrorKind::PermissionDenied);
        assert_eq!(
            refused,
            [denied, denied],
            "{placed} opened through a link inside the folder"
        );
    }
    assert_untouched(storage, &sandbox.root.join("real"), "second.bin").await;
}

async fn a_folder_that_is_a_link_is_opened(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    write_and_place(storage, &Beneath::new(sandbox.root, "chosen/placed.bin"), b"OLD").await;
    let linked = sandbox.root.join("linked");
    (sandbox.link_folder)(&linked, Path::new("chosen"));

    write_and_place(storage, &Beneath::new(&linked, "through.bin"), b"NEW").await;

    let chosen = sandbox.root.join("chosen");
    assert_eq!(read_back(storage, &chosen, "through.bin").await, b"NEW");
}

async fn a_link_at_the_part_is_refused(
    storage: &dyn StoragePort,
    sandbox: &Sandbox<'_>,
) -> Result<(), String> {
    write_and_place(storage, &Beneath::new(sandbox.root, "kept.bin"), b"KEPT").await;
    let pointed = sandbox.outside.join("pointed.bin");
    (sandbox.link_file)(&sandbox.root.join("out.bin.bwpart"), &pointed)?;
    (sandbox.link_file)(&sandbox.root.join("in.bin.bwpart"), Path::new("pointed.bin"))?;
    (sandbox.link_file)(&sandbox.root.join("on.bin.bwpart"), Path::new("kept.bin"))?;

    for name in ["out.bin", "in.bin", "on.bin"] {
        let refused = refusals(storage, sandbox.root, name).await;

        let denied = Some(StorageErrorKind::PermissionDenied);
        assert_eq!(
            refused,
            [denied, denied],
            "the part of {name} opened through a link at its name"
        );
    }
    assert_untouched(storage, sandbox.outside, "pointed.bin").await;
    assert_untouched(storage, sandbox.root, "pointed.bin").await;
    assert_eq!(read_back(storage, sandbox.root, "kept.bin").await, b"KEPT");
    Ok(())
}
