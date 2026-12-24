//! Fetching a piece into the job's parts and its part store. A fetch is
//! kept in flight across events until each of its spans is written and
//! its slot named, so a `next_event` dropped mid-write loses nothing: the
//! next one goes on with the same piece, bytes, and corruption.

use bw_core::path::PartHandle;
use bw_core::ports::StorageError;
use bw_core::ports::SwarmEvent;
use bw_core::torrent::{FilePriority, FileSpan, Metainfo, Naming};
use bytes::Bytes;

use super::SlotNaming;
use super::session::FakeSession;

/// A piece being written, and how far.
pub(super) struct Fetch {
    pub piece: u32,
    is_corrupt: bool,
    /// Some bytes of the piece go to the part store.
    is_stored: bool,
    /// The spans of the piece written so far, in order.
    written: usize,
    /// The header writes naming its slot, once taken.
    pub naming: Option<Naming>,
    /// How many times its slot was named.
    namings: u8,
}

impl FakeSession {
    /// The missing piece of the best priority, lowest first, that holds a
    /// byte of a file with a part and can be held whole.
    pub(super) fn wanted(&self, torrent: &Metainfo) -> Option<u32> {
        let priorities = self.settings().priorities.clone();
        let worth = |piece: u64| {
            let spans = torrent.spans_of_piece(piece);
            let wanted = spans.iter().filter(|span| self.has_part(span.file));
            wanted
                .map(|span| rank(priorities.get(span.file)))
                .max()
                .unwrap_or(0)
        };
        let missing = (0..torrent.piece_count())
            .filter(|&piece| !self.job.have.contains(piece as u32))
            .filter(|&piece| self.is_holdable(torrent, piece));
        let best = missing
            .map(|piece| (worth(piece), std::cmp::Reverse(piece)))
            .filter(|(worth, _)| *worth > 0)
            .max()?;
        u32::try_from(best.1.0).ok()
    }

    fn has_part(&self, file: usize) -> bool {
        self.job.parts.get(file).is_some_and(Option::is_some)
    }

    /// Whether every byte of `piece` has a place: its file's part, or a
    /// slot of the part store.
    fn is_holdable(&self, torrent: &Metainfo, piece: u64) -> bool {
        let can_store = self.job.part_store.is_some()
            && self
                .slots
                .as_ref()
                .is_some_and(|slots| slots.layout().is_shared(piece));
        let spans = torrent.spans_of_piece(piece);
        spans.iter().all(|span| self.has_part(span.file) || can_store)
    }

    /// The part and offset span `span` of `piece` is written at.
    pub(super) fn place_of(
        &self,
        torrent: &Metainfo,
        piece: u64,
        span: &FileSpan,
    ) -> Option<(PartHandle, u64)> {
        if let Some(Some(part)) = self.job.parts.get(span.file) {
            return Some((*part, span.range.start));
        }
        let store = self.job.part_store?;
        let placed = self.slots.as_ref()?.place(torrent, piece, span)?;
        Some((store, placed.start))
    }

    pub(super) async fn fetch(&mut self, torrent: &Metainfo, piece: u32) -> SwarmEvent {
        let spans = torrent.spans_of_piece(u64::from(piece));
        if self.in_flight.is_none() {
            self.start(piece, &spans);
        }
        if let Err(error) = self.write_spans(torrent, piece, &spans).await {
            self.in_flight = None;
            self.has_failed = true;
            return SwarmEvent::StorageFailed(error);
        }
        if self.is_naming_due(SlotNaming::EarlyAndAgain)
            && let Err(error) = self.name_once(piece).await
        {
            self.in_flight = None;
            self.has_failed = true;
            return SwarmEvent::StorageFailed(error);
        }
        let is_corrupt = self.in_flight.take().is_some_and(|fetch| fetch.is_corrupt);
        if is_corrupt && let Some(slots) = self.slots.as_mut() {
            slots.release(u64::from(piece));
        }
        self.finish_piece(torrent, piece, is_corrupt)
    }

    /// Writes the spans of the fetch in flight not yet written, naming the
    /// slot among them where a fault says so.
    async fn write_spans(
        &mut self,
        torrent: &Metainfo,
        piece: u32,
        spans: &[FileSpan],
    ) -> Result<(), StorageError> {
        while let Some(fetch) = self
            .in_flight
            .as_ref()
            .filter(|fetch| fetch.written < spans.len())
        {
            let (span, is_corrupt) = (&spans[fetch.written], fetch.is_corrupt);
            let is_due = self.is_naming_due(SlotNaming::InOrder);
            match self.slot_naming() {
                SlotNaming::MidSlot if is_due && !self.has_part(span.file) => {
                    self.write_named_midway(torrent, piece, span).await?;
                }
                SlotNaming::EarlyAndAgain if is_due => {
                    self.name_once(piece).await?;
                    self.write(torrent, piece, span, is_corrupt).await?;
                }
                _ => self.write(torrent, piece, span, is_corrupt).await?,
            }
            if let Some(fetch) = self.in_flight.as_mut() {
                fetch.written += 1;
            }
        }
        Ok(())
    }

    /// Writes the first half of `span`, names the slot, then writes the
    /// rest: the fault of an adapter that names a slot too early.
    async fn write_named_midway(
        &mut self,
        torrent: &Metainfo,
        piece: u32,
        span: &FileSpan,
    ) -> Result<(), StorageError> {
        let is_corrupt = self.in_flight.as_ref().is_some_and(|fetch| fetch.is_corrupt);
        let middle = span.range.start + (span.range.end - span.range.start) / 2;
        let head = FileSpan {
            file: span.file,
            range: span.range.start..middle,
        };
        self.write(torrent, piece, &head, is_corrupt).await?;
        self.name_once(piece).await?;
        let tail = FileSpan {
            file: span.file,
            range: middle..span.range.end,
        };
        self.write(torrent, piece, &tail, is_corrupt).await
    }

    /// Whether the slot of the fetch in flight is still to be named: it is
    /// stored, hashed right, and was not named yet, or only early when
    /// `again` is the scripted fault.
    fn is_naming_due(&self, again: SlotNaming) -> bool {
        let Some(fetch) = self.in_flight.as_ref() else {
            return false;
        };
        let is_named_enough = fetch.namings > u8::from(self.slot_naming() == again);
        fetch.is_stored && !fetch.is_corrupt && !is_named_enough
    }

    async fn name_once(&mut self, piece: u32) -> Result<(), StorageError> {
        self.name_slot(piece).await?;
        if let Some(fetch) = self.in_flight.as_mut() {
            fetch.namings += 1;
        }
        Ok(())
    }

    /// Puts `piece` in flight, taking a slot of the part store for it
    /// when some of `spans` have no part.
    fn start(&mut self, piece: u32, spans: &[FileSpan]) {
        let is_corrupt = self.context.seeded.script.corrupt.contains(&piece) && self.corrupted.insert(piece);
        let is_stored = spans.iter().any(|span| !self.has_part(span.file));
        if let Some(slots) = self.slots.as_mut().filter(|_| is_stored) {
            slots.take(u64::from(piece));
        }
        self.in_flight = Some(Fetch {
            piece,
            is_corrupt,
            is_stored,
            written: 0,
            naming: None,
            namings: 0,
        });
    }

    async fn write(
        &self,
        torrent: &Metainfo,
        piece: u32,
        span: &FileSpan,
        is_corrupt: bool,
    ) -> Result<(), StorageError> {
        let (part, offset) = self
            .place_of(torrent, u64::from(piece), span)
            .expect("a held piece has a place for every byte");
        let range = usize::try_from(span.range.start).expect("in memory")
            ..usize::try_from(span.range.end).expect("in memory");
        let mut data = self.context.seeded.files[span.file][range].to_vec();
        if is_corrupt {
            data[0] ^= 0xff;
        }
        self.context
            .storage
            .write_at(&part, offset, Bytes::from(data))
            .await
    }

    fn finish_piece(&mut self, torrent: &Metainfo, piece: u32, is_corrupt: bool) -> SwarmEvent {
        let size = torrent.piece_size(u64::from(piece));
        self.stats.downloaded += size;
        self.stats.download_rate = size;
        self.has_stats_due = true;
        if is_corrupt {
            return SwarmEvent::PieceFailed(piece);
        }
        self.job.have.insert(piece);
        self.durable_due = Some(piece);
        self.verified += 1;
        SwarmEvent::PieceVerified(piece)
    }
}

fn rank(priority: Option<&FilePriority>) -> u8 {
    match priority {
        Some(FilePriority::High) => 3,
        Some(FilePriority::Normal) => 2,
        Some(FilePriority::Low) => 1,
        Some(FilePriority::Skip) | None => 0,
    }
}
