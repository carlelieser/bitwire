//! Which of a torrent's files download, and how eagerly (FEATURES F-2.10,
//! "File selection").

use std::ops::RangeInclusive;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::limits::{MAX_FILES, MAX_SELECTED_RANGES};
use super::metainfo::{Metainfo, TorrentFile};

/// The files a magnet link's `so` names (BEP 53), as ranges of indices,
/// ascending and merged: at most `MAX_SELECTED_RANGES`, whatever they
/// cover, so reading one costs what its text is long.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedFiles(Vec<RangeInclusive<u32>>);

impl SelectedFiles {
    /// `0,2,4-6`; `None` when a part is not an index or a range, an index
    /// is past the most files a torrent may have, or there are more than
    /// `MAX_SELECTED_RANGES` parts.
    pub fn parse(value: &str) -> Option<Self> {
        if value.split(',').count() > MAX_SELECTED_RANGES {
            return None;
        }
        let mut ranges = value.split(',').map(range).collect::<Option<Vec<_>>>()?;
        ranges.sort_unstable_by_key(|range| *range.start());
        let mut merged: Vec<RangeInclusive<u32>> = Vec::with_capacity(ranges.len());
        for range in ranges {
            match merged.last_mut() {
                Some(last) if *range.start() <= last.end().saturating_add(1) => {
                    *last = *last.start()..=*last.end().max(range.end());
                }
                _ => merged.push(range),
            }
        }
        Some(Self(merged))
    }

    pub fn ranges(&self) -> &[RangeInclusive<u32>] {
        &self.0
    }

    pub fn contains(&self, index: u32) -> bool {
        let after = self.0.partition_point(|range| *range.start() <= index);
        after > 0 && self.0[after - 1].contains(&index)
    }
}

/// `4` or `4-6`, within the most files a torrent may have.
fn range(part: &str) -> Option<RangeInclusive<u32>> {
    let limit = u32::try_from(MAX_FILES).ok()?;
    let (first, last) = part.split_once('-').unwrap_or((part, part));
    let first: u32 = first.trim().parse().ok()?;
    let last: u32 = last.trim().parse().ok()?;
    (first <= last && last < limit).then_some(first..=last)
}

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
/// order; files that are never written stay `skip`. A selection is made
/// from its torrent and keeps each file's size, so it always has one
/// priority per file of that torrent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    priorities: Vec<FilePriority>,
    /// Each file's size; `None` for a file that is never written.
    sizes: Box<[Option<u64>]>,
}

impl Selection {
    /// Every written file of `torrent` at `normal`.
    pub fn all(torrent: &Metainfo) -> Self {
        Self::chosen(torrent, |_| true)
    }

    /// Only the written files in `chosen`, at `normal`, as a magnet link's
    /// `so` asks; an index past the last is ignored.
    pub fn only(torrent: &Metainfo, chosen: &SelectedFiles) -> Self {
        Self::chosen(torrent, |index| {
            u32::try_from(index).is_ok_and(|index| chosen.contains(index))
        })
    }

    /// The priorities as stored, when there is one per file of `torrent`
    /// and every file that is never written is `skip`.
    pub fn from_priorities(torrent: &Metainfo, priorities: Vec<FilePriority>) -> Option<Self> {
        let sizes = sizes_of(torrent);
        let is_valid = priorities.len() == sizes.len()
            && sizes
                .iter()
                .zip(&priorities)
                .all(|(size, priority)| size.is_some() || !priority.is_selected());
        is_valid.then_some(Self { priorities, sizes })
    }

    pub fn priorities(&self) -> &[FilePriority] {
        &self.priorities
    }

    /// Sets file `file`'s priority; `false`, changing nothing, when the
    /// torrent has no such file or it is never written and so stays `skip`.
    pub fn set(&mut self, file: usize, priority: FilePriority) -> bool {
        let fits = self
            .sizes
            .get(file)
            .is_some_and(|size| size.is_some() || !priority.is_selected());
        if fits {
            self.priorities[file] = priority;
        }
        fits
    }

    /// Whether at least one file downloads; a job with none is refused.
    pub fn has_any(&self) -> bool {
        self.priorities.iter().any(|priority| priority.is_selected())
    }

    /// The bytes the selected files hold.
    pub fn selected_size(&self) -> u64 {
        self.priorities
            .iter()
            .zip(self.sizes.iter())
            .filter(|(priority, _)| priority.is_selected())
            .filter_map(|(_, size)| *size)
            .sum()
    }

    /// Every written file whose index `is_chosen` at `normal`.
    fn chosen(torrent: &Metainfo, is_chosen: impl Fn(usize) -> bool) -> Self {
        let sizes = sizes_of(torrent);
        let priorities = sizes
            .iter()
            .enumerate()
            .map(|(index, size)| {
                if size.is_some() && is_chosen(index) {
                    FilePriority::Normal
                } else {
                    FilePriority::Skip
                }
            })
            .collect();
        Self { priorities, sizes }
    }
}

fn sizes_of(torrent: &Metainfo) -> Box<[Option<u64>]> {
    let size = |file: &TorrentFile| file.is_written().then_some(file.size);
    torrent.files().iter().map(size).collect()
}
