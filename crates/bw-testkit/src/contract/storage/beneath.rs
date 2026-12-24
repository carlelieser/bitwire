//! `prepare_beneath` opens a part beneath a folder and never outside it:
//! a name that climbs out, a link that leads out at any component, and a
//! link at the part's own name each fail, and leave nothing outside; a
//! link that stays beneath the folder is followed.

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
    /// Makes a link at its first path pointing to its second, which is
    /// read from the link's folder when relative.
    pub link: &'a dyn Fn(&Path, &Path),
}

/// Runs every case in `sandbox`.
pub async fn run(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    a_part_opens_beneath_its_folder(storage, sandbox.root).await;
    a_name_that_climbs_out_is_refused(storage, sandbox).await;
    a_link_out_of_the_folder_is_refused(storage, sandbox).await;
    a_link_that_stays_beneath_is_followed(storage, sandbox).await;
    a_link_at_the_part_is_refused(storage, sandbox).await;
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

/// Nothing is there, nor a part, at `name` in the outside folder.
async fn assert_untouched(storage: &dyn StoragePort, outside: &Path, name: &str) {
    let file = TargetPath::new(outside.join(name)).expect("absolute");
    assert_eq!(storage.exists(&file).await, Ok(false), "{name} was made outside");
    let part = storage.part_size(&file).await.expect("part_size");
    assert_eq!(part, None, "a part of {name} was made outside");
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
        let file = Beneath::new(sandbox.root, placed.as_str());
        let opened = storage.prepare_beneath(&file, None, Preallocate::None).await;

        let kind = opened.map(drop).map_err(|error| error.kind);
        assert_eq!(kind, Err(StorageErrorKind::NotFound), "{placed:?} opened");
    }
    assert_untouched(storage, sandbox.outside, "climbed.bin").await;
}

async fn a_link_out_of_the_folder_is_refused(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    (sandbox.link)(&sandbox.root.join("away"), sandbox.outside);
    (sandbox.link)(&sandbox.root.join("up"), Path::new(".."));
    let names = ["away/escaped.bin", "away/deeper/escaped.bin", "up/escaped.bin"];
    for placed in names {
        let file = Beneath::new(sandbox.root, placed);
        let opened = storage.prepare_beneath(&file, None, Preallocate::None).await;

        assert!(
            opened.is_err(),
            "{placed} opened through a link out of the folder"
        );
    }
    assert_untouched(storage, sandbox.outside, "escaped.bin").await;
    assert_untouched(storage, sandbox.outside, "deeper").await;
}

async fn a_link_that_stays_beneath_is_followed(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    write_and_place(storage, &Beneath::new(sandbox.root, "real/first.bin"), b"ONE").await;
    (sandbox.link)(&sandbox.root.join("alias"), Path::new("real"));

    write_and_place(storage, &Beneath::new(sandbox.root, "alias/second.bin"), b"TWO").await;

    assert_eq!(read_back(storage, sandbox.root, "real/second.bin").await, b"TWO");
}

async fn a_link_at_the_part_is_refused(storage: &dyn StoragePort, sandbox: &Sandbox<'_>) {
    let pointed = sandbox.outside.join("pointed.bin");
    (sandbox.link)(&sandbox.root.join("out.bin.bwpart"), &pointed);
    (sandbox.link)(&sandbox.root.join("in.bin.bwpart"), Path::new("pointed.bin"));

    for name in ["out.bin", "in.bin"] {
        let file = Beneath::new(sandbox.root, name);
        let opened = storage.prepare_beneath(&file, Some(4), Preallocate::Auto).await;

        assert!(
            opened.is_err(),
            "the part of {name} opened through a link at its name"
        );
    }
    assert_untouched(storage, sandbox.outside, "pointed.bin").await;
    assert_untouched(storage, sandbox.root, "pointed.bin").await;
}
