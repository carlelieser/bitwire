//! Each file is opened beneath the job's folder first, so a link at its
//! name stays.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use bw_core::path::{PART_EXTENSION, TargetPath};
use bw_core::ports::{Beneath, FileAction, FileState, RemovalFile, StorageErrorKind, StoragePort, Trashed};

use crate::remove_torrent::{discard_own, trash_own};

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub action: FileAction,
    pub target: TargetPath,
    pub place: Beneath,
}

impl Entry {
    pub fn row(&self) -> RemovalFile {
        let path = match self.action {
            FileAction::Trash => self.target.as_path().to_path_buf(),
            FileAction::Delete => self.target.part_path(),
        };
        RemovalFile {
            path,
            action: self.action,
            state: FileState::Pending,
        }
    }

    pub fn of_row(folder: &Path, file: &RemovalFile) -> Option<Self> {
        let target = match file.action {
            FileAction::Trash => file.path.clone(),
            FileAction::Delete => without_part_extension(&file.path)?,
        };
        let names = target.strip_prefix(folder).ok()?.components();
        let names: Option<Vec<&str>> = names
            .map(|name| match name {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        let place = Beneath::new(folder, names?.join("/"));
        Some(Self {
            action: file.action,
            target: TargetPath::new(target).ok()?,
            place,
        })
    }
}

fn without_part_extension(part: &Path) -> Option<PathBuf> {
    let name = part.file_name()?.to_str()?;
    let target = name.strip_suffix(PART_EXTENSION)?.strip_suffix('.')?;
    Some(part.with_file_name(target))
}

pub(crate) async fn work_on(
    storage: &dyn StoragePort,
    entry: &Entry,
) -> Result<Option<Trashed>, StorageErrorKind> {
    match entry.action {
        FileAction::Trash => trash_own(storage, &entry.target, &entry.place).await,
        FileAction::Delete => discard_own(storage, &entry.target, &entry.place)
            .await
            .map(|()| None),
    }
}

pub(crate) fn state_of(trashed: Option<&Trashed>) -> FileState {
    match trashed {
        Some(Trashed::Restorable(name)) => FileState::Trashed(Some(name.clone())),
        Some(Trashed::Final) => FileState::Trashed(None),
        None => FileState::Deleted,
    }
}

pub(crate) async fn remove_folders<'a>(
    storage: &dyn StoragePort,
    folder: &Path,
    paths: impl Iterator<Item = &'a Path>,
) -> Option<StorageErrorKind> {
    let mut folders = BTreeSet::new();
    for path in paths {
        let parents = path.ancestors().skip(1);
        let beneath = parents.take_while(|parent| *parent != folder && parent.starts_with(folder));
        folders.extend(beneath.map(|parent| (parent.components().count(), parent.to_path_buf())));
    }
    let mut refused = None;
    for (_, each) in folders.iter().rev() {
        if let Err(error) = storage.remove_dir_if_empty(each).await {
            refused.get_or_insert(error.kind);
        }
    }
    refused
}
