//! The failures the person has not seen, kept across restarts as job ids
//! only, in the shell's own file in the data folder. The engine makes that
//! folder, owner-only (ARCHITECTURE §9.1); the shell never does. It reads
//! and writes there only once the folder passes its own check, and only
//! through the folder's checked handle, so no link planted there is
//! followed (#489); until then nothing is read or written.

use std::collections::{BTreeSet, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bw_private::CheckedFolder;
use serde::{Deserialize, Serialize};

use super::face::FAILED_VIEW;

pub const FILE_NAME: &str = "unseen-failures.json";
/// Written whole, then renamed to [`FILE_NAME`].
const TEMPORARY: &str = "unseen-failures.json.tmp";

pub fn is_seen_now(is_main_focused: bool, shown_view: Option<&str>) -> bool {
    is_main_focused && shown_view == Some(FAILED_VIEW)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Contents {
    job_ids: BTreeSet<String>,
}

pub struct Store {
    data_dir: PathBuf,
    folder: Option<CheckedFolder>,
    saved: HashSet<String>,
}

pub struct Opened {
    pub store: Store,
    pub ids: HashSet<String>,
    pub problem: Option<io::ErrorKind>,
    pub unwritten: Option<io::ErrorKind>,
}

type Found = (HashSet<String>, Option<io::ErrorKind>, Option<io::ErrorKind>);

impl Store {
    /// A folder that fails the check (or the engine would still repair, #553)
    /// or a missing or unusable file starts empty.
    pub fn open_in(data_dir: &Path) -> Opened {
        let folder = writable(data_dir);
        let (ids, problem, unwritten) = folder.as_ref().map_or_else(Found::default, found_in);
        let store = Self {
            data_dir: data_dir.to_owned(),
            folder,
            saved: ids.clone(),
        };
        Opened {
            store,
            ids,
            problem,
            unwritten,
        }
    }

    /// Until the engine has made the folder private, `ids` are kept to write
    /// later. A failed write is not repeated until the set changes.
    pub fn save_if_changed(&mut self, ids: &HashSet<String>) -> io::Result<bool> {
        if *ids == self.saved {
            return Ok(false);
        }
        if self.folder.is_none() {
            self.folder = writable(&self.data_dir);
        }
        let Some(folder) = &self.folder else {
            return Ok(false);
        };
        self.saved.clone_from(ids);
        write(folder, ids)?;
        Ok(true)
    }
}

fn writable(data_dir: &Path) -> Option<CheckedFolder> {
    CheckedFolder::open(data_dir)
        .ok()
        .filter(CheckedFolder::can_write)
}

fn found_in(folder: &CheckedFolder) -> Found {
    match read(folder) {
        Ok(ids) => (ids, None, None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Found::default(),
        Err(error) => (HashSet::new(), Some(error.kind()), start_anew(folder)),
    }
}

fn start_anew(folder: &CheckedFolder) -> Option<io::ErrorKind> {
    write(folder, &HashSet::new()).err().map(|error| error.kind())
}

fn read(folder: &CheckedFolder) -> io::Result<HashSet<String>> {
    let bytes = folder.read(FILE_NAME)?;
    let contents: Contents =
        serde_json::from_slice(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(contents.job_ids.into_iter().collect())
}

/// Anything at the temporary name that is not the user's own file, a link
/// included, stops the write.
fn write(folder: &CheckedFolder, ids: &HashSet<String>) -> io::Result<()> {
    let contents = Contents {
        job_ids: ids.iter().cloned().collect(),
    };
    let text = serde_json::to_vec(&contents).map_err(io::Error::other)?;
    if let Err(error) = folder.remove_file(TEMPORARY)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let mut file = folder.create_new(TEMPORARY)?;
    file.write_all(&text)?;
    file.sync_all()?;
    folder.rename(TEMPORARY, FILE_NAME)
}
