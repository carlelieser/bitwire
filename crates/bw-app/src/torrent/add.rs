//! Adding torrent jobs (FEATURES F-2.10): from a `.torrent` file's bytes
//! or a magnet link, each stored under the magnet link of its hashes alone.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::ids::QueueId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::torrent::{
    FilePriority, InfoHashes, Magnet, Metainfo, PieceSet, Selection, StoredMetainfo, SwarmOptions,
    TorrentProgress, TorrentRecord,
};

use super::TorrentRefusal;
use crate::add::{AddJob, Added, Batch, NewJob};
use crate::{AppError, Engine};

/// What a torrent job is added from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TorrentSource {
    /// A `.torrent` file's bytes, at most 32 MiB.
    File(Arc<Vec<u8>>),
    /// A magnet link.
    Magnet(String),
}

/// A new torrent job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTorrent {
    pub source: TorrentSource,
    /// Absolute folder; `None` uses the queue's, else `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// `None` adds to the default queue.
    pub queue: Option<QueueId>,
    /// One per file of a `.torrent`, in its order; `None` downloads every
    /// written file at normal. A magnet link's files are chosen by its
    /// `so`, or are all, once its metadata arrives.
    pub priorities: Option<Vec<FilePriority>>,
    pub options: SwarmOptions,
}

impl NewTorrent {
    pub fn new(source: TorrentSource) -> Self {
        Self {
            source,
            directory: None,
            queue: None,
            priorities: None,
            options: SwarmOptions::default(),
        }
    }
}

/// What an add stores for a torrent job beside its row.
#[derive(Clone, Debug)]
pub(crate) struct TorrentRow {
    pub record: TorrentRecord,
    /// `None` until the torrent's metadata is known.
    pub progress: Option<TorrentProgress>,
    /// The torrent's name, or the magnet link's `dn`, else its hash.
    pub name: String,
    /// The bytes of the selected files, once the metadata is known.
    pub selected: Option<u64>,
    pub options: SwarmOptions,
}

impl TorrentRow {
    /// The row of a `.torrent` file and the input it is stored under.
    fn of_file(
        bytes: Arc<Vec<u8>>,
        priorities: Option<Vec<FilePriority>>,
    ) -> Result<(Locator, Self), TorrentRefusal> {
        let torrent = Metainfo::parse(&bytes).map_err(TorrentRefusal::Metainfo)?;
        let selection = match priorities {
            None => Selection::all(&torrent),
            Some(priorities) => {
                Selection::from_priorities(&torrent, priorities).ok_or(TorrentRefusal::Priorities)?
            }
        };
        if !selection.has_any() {
            return Err(TorrentRefusal::NothingSelected);
        }
        let row = Self {
            name: torrent.name().to_owned(),
            selected: Some(selection.selected_size()),
            progress: Some(fresh_progress(&torrent)),
            record: TorrentRecord {
                metainfo: Some(StoredMetainfo::Torrent(bytes)),
                priorities: selection.priorities().to_vec(),
                ..TorrentRecord::default()
            },
            options: SwarmOptions::default(),
        };
        Ok((input_of(&torrent.info_hashes()), row))
    }

    /// The row of a magnet link and the input it is stored under; the
    /// link itself is kept for its trackers, peers, and `so`.
    pub fn of_magnet(text: &str) -> Result<(Locator, Self), TorrentRefusal> {
        let magnet = Magnet::parse(text).map_err(TorrentRefusal::Magnet)?;
        let hashes = magnet.info_hashes;
        let row = Self {
            name: magnet.display_name.unwrap_or_else(|| hashes.primary_hex()),
            selected: None,
            progress: None,
            record: TorrentRecord {
                magnet: Some(text.to_owned()),
                ..TorrentRecord::default()
            },
            options: SwarmOptions::default(),
        };
        Ok((input_of(&hashes), row))
    }

    /// Gives `record`, as an add made it, what the torrent says.
    pub fn shape(&self, record: &mut JobRecord) {
        record.total_bytes = self.selected;
        record.swarm = self.options;
    }
}

/// What a torrent job has done before it first runs: nothing.
pub(crate) fn fresh_progress(torrent: &Metainfo) -> TorrentProgress {
    let pieces = u32::try_from(torrent.piece_count()).unwrap_or(u32::MAX);
    TorrentProgress {
        have: PieceSet::empty(pieces),
        ..TorrentProgress::default()
    }
}

/// The input a torrent job keeps: the magnet link of its hashes alone.
fn input_of(hashes: &InfoHashes) -> Locator {
    Locator::parse(&hashes.magnet()).expect("a magnet link of hashes is a locator")
}

/// A torrent row for `new` when its input is a magnet link, with the input
/// it is stored under in place of the link.
pub(crate) fn magnet_row(new: &mut NewJob) -> Result<Option<TorrentRow>, AppError> {
    let Locator::Magnet(magnet) = &new.job.input else {
        return Ok(None);
    };
    let (input, row) = TorrentRow::of_magnet(magnet.as_str()).map_err(AppError::Torrent)?;
    new.job.input = input;
    Ok(Some(row))
}

impl Engine {
    /// Adds torrent jobs, every one or, when one is refused, none, with
    /// duplicates settled as `on_duplicate` says: one torrent added again
    /// is a duplicate, whether from its file or a magnet link of any of
    /// its hashes (FEATURES F-1.1, F-2.10).
    pub async fn add_torrents(
        &self,
        adds: Vec<NewTorrent>,
        on_duplicate: OnDuplicate,
    ) -> Result<Added, AppError> {
        let mut rows = Vec::with_capacity(adds.len());
        for (index, add) in adds.into_iter().enumerate() {
            let (input, mut row) = match add.source {
                TorrentSource::File(bytes) => TorrentRow::of_file(bytes, add.priorities),
                TorrentSource::Magnet(text) => TorrentRow::of_magnet(&text),
            }
            .map_err(|refusal| AppError::Torrent(refusal).at_row(index))?;
            row.options = add.options;
            let job = AddJob {
                input,
                directory: add.directory,
                queue: add.queue,
            };
            rows.push((NewJob::from(job), Some(row)));
        }
        let batch = Batch {
            on_duplicate,
            start: AddStart::Queued,
        };
        self.add_rows(rows, batch).await
    }
}
