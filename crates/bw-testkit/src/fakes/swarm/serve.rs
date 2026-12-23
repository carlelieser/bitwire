//! Serving pieces a stand-in peer asked for: each is read back from the
//! job's parts and part store, so a piece reported verified but not held
//! whole on disk serves wrong bytes.

use bw_core::ports::{StorageError, SwarmEvent};
use bw_core::torrent::Metainfo;

use super::lock;
use super::session::FakeSession;

impl FakeSession {
    /// The answer to the oldest request, if any came; a request is taken
    /// off only once it is answered, so a dropped event loses none.
    pub(super) async fn serve(&mut self, torrent: &Metainfo) -> Option<SwarmEvent> {
        let piece = {
            let shared = lock(&self.context.records);
            shared.requests.get(&self.job.job)?.front().copied()?
        };
        if self.settings().rates.1 == Some(0) {
            return Some(self.held());
        }
        let served = match self.job.have.contains(piece) {
            true => Some(self.read_piece(torrent, piece).await),
            false => None,
        };
        let mut shared = lock(&self.context.records);
        if let Some(queue) = shared.requests.get_mut(&self.job.job) {
            queue.pop_front();
        }
        match served {
            Some(Ok(bytes)) => {
                self.stats.uploaded += bytes.len() as u64;
                self.stats.upload_rate = bytes.len() as u64;
                shared.received.insert((self.job.job, piece), bytes);
                Some(SwarmEvent::Stats(self.stats))
            }
            Some(Err(error)) => {
                self.has_failed = true;
                Some(SwarmEvent::StorageFailed(error))
            }
            None => Some(SwarmEvent::Stats(self.stats)),
        }
    }

    /// The bytes of `piece` as the job's storage holds them; padding reads
    /// as zeros.
    async fn read_piece(&self, torrent: &Metainfo, piece: u32) -> Result<Vec<u8>, StorageError> {
        let start = u64::from(piece) * torrent.piece_length();
        let size = usize::try_from(torrent.piece_size(u64::from(piece))).expect("in memory");
        let mut bytes = vec![0; size];
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let (part, offset) = self
                .place_of(torrent, u64::from(piece), &span)
                .expect("a held piece has a place for every byte");
            let length = span.range.end - span.range.start;
            let read = self
                .context
                .storage
                .read_at(&part, offset..offset + length)
                .await?;
            let file = &torrent.files()[span.file];
            let at = usize::try_from(file.offset + span.range.start - start).expect("in memory");
            bytes[at..at + read.len()].copy_from_slice(&read);
        }
        Ok(bytes)
    }
}
