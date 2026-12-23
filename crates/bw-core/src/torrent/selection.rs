//! Which of a torrent's files download, and how eagerly (FEATURES F-2.10,
//! "File selection").

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::metainfo::{Metainfo, TorrentFile};

/// A file's priority; `skip` leaves it out. Peers are asked for the
/// pieces of higher files first.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FilePriority {
    Skip,
    Low,
    #[default]
    Normal,
    High,
}

impl FilePriority {
    pub const ALL: [Self; 4] = [Self::Skip, Self::Low, Self::Normal, Self::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|priority| priority.name() == name)
    }

    pub fn is_selected(self) -> bool {
        self != Self::Skip
    }
}

/// The priorities of a torrent's files, one per file in the torrent's
/// order; files that are never written stay `skip`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection(Vec<FilePriority>);

impl Selection {
    /// Every written file of `torrent` at `normal`.
    pub fn all(torrent: &Metainfo) -> Self {
        let priority = |file: &TorrentFile| {
            if file.is_written() {
                FilePriority::Normal
            } else {
                FilePriority::Skip
            }
        };
        Self(torrent.files().iter().map(priority).collect())
    }

    /// Only the written files in `chosen` (indices), at `normal`, as a
    /// magnet link's `so` asks; an index past the last is ignored.
    pub fn only(torrent: &Metainfo, chosen: &[u32]) -> Self {
        let files = torrent.files();
        let mut selection = Self(vec![FilePriority::Skip; files.len()]);
        for &index in chosen {
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            if files.get(index).is_some_and(TorrentFile::is_written) {
                selection.0[index] = FilePriority::Normal;
            }
        }
        selection
    }

    /// The priorities as stored, when there is one per file of `torrent`
    /// and every file that is never written is `skip`.
    pub fn from_priorities(torrent: &Metainfo, priorities: Vec<FilePriority>) -> Option<Self> {
        let files = torrent.files();
        let is_valid = priorities.len() == files.len()
            && files
                .iter()
                .zip(&priorities)
                .all(|(file, priority)| file.is_written() || !priority.is_selected());
        is_valid.then_some(Self(priorities))
    }

    pub fn priorities(&self) -> &[FilePriority] {
        &self.0
    }

    /// Sets file `file`'s priority; `false`, changing nothing, when
    /// `torrent` has no such file or it is never written and so stays `skip`.
    pub fn set(&mut self, torrent: &Metainfo, file: usize, priority: FilePriority) -> bool {
        let Some(listed) = torrent.files().get(file) else {
            return false;
        };
        let fits = file < self.0.len() && (listed.is_written() || !priority.is_selected());
        if fits {
            self.0[file] = priority;
        }
        fits
    }

    /// Whether at least one file downloads; a job with none is refused.
    pub fn has_any(&self) -> bool {
        self.0.iter().any(|priority| priority.is_selected())
    }

    /// The bytes the selected files of `torrent` hold.
    pub fn selected_size(&self, torrent: &Metainfo) -> u64 {
        self.0
            .iter()
            .zip(torrent.files())
            .filter(|(priority, _)| priority.is_selected())
            .map(|(_, file)| file.size)
            .sum()
    }
}
