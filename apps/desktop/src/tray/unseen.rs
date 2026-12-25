//! The failures the person has not seen, kept across restarts as job ids
//! only, in the shell's own file in the data folder. The engine makes that
//! folder, owner-only (ARCHITECTURE §9.1); the shell never does, so until
//! it is there nothing is written.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::face::FAILED_VIEW;

pub const FILE_NAME: &str = "unseen-failures.json";

/// Failures count as seen only while they can be seen: the main window has
/// focus and shows the Failed view. `shown_view` is the view's stored key.
pub fn is_seen_now(is_main_focused: bool, shown_view: Option<&str>) -> bool {
    is_main_focused && shown_view == Some(FAILED_VIEW)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Contents {
    job_ids: BTreeSet<String>,
}

pub struct Store {
    path: PathBuf,
    saved: HashSet<String>,
}

/// What opening the file found.
pub struct Opened {
    pub store: Store,
    pub ids: HashSet<String>,
    /// Why the file, which existed, could not be used; it was started anew.
    pub problem: Option<io::ErrorKind>,
    /// Why the empty file that starts it anew could not be written; the
    /// next start meets the unusable one again.
    pub unwritten: Option<io::ErrorKind>,
}

impl Store {
    /// A missing file starts empty; an unusable one starts empty and is
    /// written again, so the next start does not meet it a second time.
    pub fn open(path: PathBuf) -> Opened {
        let (ids, problem, unwritten) = match read(&path) {
            Ok(ids) => (ids, None, None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (HashSet::new(), None, None),
            Err(error) => (HashSet::new(), Some(error.kind()), start_anew(&path)),
        };
        let store = Self {
            path,
            saved: ids.clone(),
        };
        Opened {
            store,
            ids,
            problem,
            unwritten,
        }
    }

    /// Writes `ids` when they differ from what was last written or read,
    /// and the data folder is there: until the engine has made it they are
    /// kept to write later. A failed write is not repeated until the set
    /// changes again.
    pub fn save_if_changed(&mut self, ids: &HashSet<String>) -> io::Result<bool> {
        let is_folder_made = self.path.parent().is_some_and(Path::is_dir);
        if *ids == self.saved || !is_folder_made {
            return Ok(false);
        }
        self.saved.clone_from(ids);
        write(&self.path, ids)?;
        Ok(true)
    }
}

/// Writes an empty file over the unusable one; returns why it could not.
fn start_anew(path: &Path) -> Option<io::ErrorKind> {
    write(path, &HashSet::new()).err().map(|error| error.kind())
}

fn read(path: &Path) -> io::Result<HashSet<String>> {
    let text = fs::read_to_string(path)?;
    let contents: Contents =
        serde_json::from_str(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(contents.job_ids.into_iter().collect())
}

/// Writes a temporary file beside the target, then renames it over.
fn write(path: &Path, ids: &HashSet<String>) -> io::Result<()> {
    let contents = Contents {
        job_ids: ids.iter().cloned().collect(),
    };
    let text = serde_json::to_vec(&contents).map_err(io::Error::other)?;
    let temporary = path.with_extension("json.tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(&text)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}
