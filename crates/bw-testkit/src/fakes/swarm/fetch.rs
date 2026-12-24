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
    /// The spans of the piece written so far, in order.
    written: usize,
    /// The header writes naming its slot, when it took one now.
    pub naming: Option<Naming>,
    /// How many times its slot was named.
    namings: u8,
}

impl FakeSession {
    /// The missing piece of the best priority, lowest first, that holds a
    /// byte of a file with a part, can be held whole, and did not stall.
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
            .filter(|&piece| !self.stalled.contains(&(piece as u32)))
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
        if self.context.seeded.script.stalls.contains(&piece) {
            self.in_flight = None;
            self.stalled.insert(piece);
            return SwarmEvent::Stats(self.stats);
        }
        let is_corrupt = self.in_flight.take().is_some_and(|fetch| fetch.is_corrupt);
        let event = self.finish_piece(torrent, piece, is_corrupt);
        self.report(torrent, event).await
    }

    /// Writes the spans of the fetch in flight not yet written, naming the
    /// slot before the first, or where a fault says so; a piece whose
    /// peers stall stops after its first span.
    async fn write_spans(
        &mut self,
        torrent: &Metainfo,
        piece: u32,
        spans: &[FileSpan],
    ) -> Result<(), StorageError> {
        let end = match self.context.seeded.script.stalls.contains(&piece) {
            true => 1,
            false => spans.len(),
        };
        while let Some(fetch) = self.in_flight.as_ref().filter(|fetch| fetch.written < end) {
            let (span, is_corrupt) = (&spans[fetch.written], fetch.is_corrupt);
            let is_due = self.is_naming_due(1);
            match self.slot_naming() {
                SlotNaming::MidSlot if is_due && !self.has_part(span.file) => {
                    self.write_named_midway(torrent, piece, span).await?;
                }
                SlotNaming::MidSlot => self.write(torrent, piece, span, is_corrupt).await?,
                _ if is_due => {
                    self.name_once(piece).await?;
                    self.write(torrent, piece, span, is_corrupt).await?;
                }
                _ => self.write(torrent, piece, span, is_corrupt).await?,
            }
            if let Some(fetch) = self.in_flight.as_mut() {
                fetch.written += 1;
            }
        }
        if self.slot_naming() == SlotNaming::Twice && self.is_naming_due(2) {
            self.name_once(piece).await?;
        }
        Ok(())
    }

    /// Writes the first half of `span`, names the slot, then writes the
    /// rest: the fault of an adapter that names a slot too late.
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

    /// Whether the fetch in flight took its slot now and named it fewer
    /// than `times` times.
    fn is_naming_due(&self, times: u8) -> bool {
        let Some(fetch) = self.in_flight.as_ref() else {
            return false;
        };
        fetch.naming.is_some() && fetch.namings < times
    }

    async fn name_once(&mut self, piece: u32) -> Result<(), StorageError> {
        self.name_slot(piece).await?;
        if let Some(fetch) = self.in_flight.as_mut() {
            fetch.namings += 1;
        }
        Ok(())
    }

    /// Puts `piece` in flight, taking the next slot of the part store for
    /// it when some of `spans` have no part and it holds none.
    fn start(&mut self, piece: u32, spans: &[FileSpan]) {
        let is_corrupt = self.context.seeded.script.corrupt.contains(&piece) && self.corrupted.insert(piece);
        let is_stored = spans.iter().any(|span| !self.has_part(span.file));
        let taken = self
            .slots
            .as_mut()
            .filter(|_| is_stored)
            .and_then(|slots| slots.take(u64::from(piece)));
        self.in_flight = Some(Fetch {
            piece,
            is_corrupt,
            written: 0,
            naming: taken.and_then(|taken| taken.naming),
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
        if self.context.seeded.script.skips_store_writes && Some(part) == self.job.part_store {
            return Ok(());
        }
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

    /// `event`, or first the `Durable` that follows it, as a broken
    /// adapter the script makes reports a piece durable before verified;
    /// or `event` followed by its piece failing, as another reports.
    async fn report(&mut self, torrent: &Metainfo, event: SwarmEvent) -> SwarmEvent {
        let SwarmEvent::PieceVerified(piece) = event else {
            return event;
        };
        let script = &self.context.seeded.script;
        if script.fails_after_verified {
            self.pending = Some(SwarmEvent::PieceFailed(piece));
            return event;
        }
        if !script.reports_durable_first {
            return event;
        }
        let Some(durable) = self.make_durable(torrent).await else {
            return event;
        };
        self.pending = Some(event);
        durable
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
