//! Reading a torrent job's trackers, as a client shows them.

use bw_core::ids::JobId;

use super::{TrackerView, parse_stored, sources, view};
use crate::{AppError, Engine};

impl Engine {
    /// The trackers of torrent job `id` by origin, in their tiers: with
    /// what each said while the job runs, else as listed.
    pub async fn torrent_trackers(&self, id: JobId) -> Result<Vec<TrackerView>, AppError> {
        let shared = &self.core.shared;
        shared.jobs.get(id).await?;
        if let Some(views) = shared.announcing.view(id) {
            return Ok(views);
        }
        let record = shared.jobs.state.torrent(id).await?;
        let record = record.ok_or_else(|| AppError::InvalidInput(format!("job {id} is not a torrent's")))?;
        let parsed = record.metainfo.as_ref().map(parse_stored).transpose();
        let parsed = parsed.map_err(|error| AppError::InvalidInput(error.to_string()))?;
        let tiers = sources::tiers_of(&record, parsed.as_ref().map(|(_, sources)| sources));
        let listed = tiers.iter().enumerate().flat_map(|(tier, urls)| {
            urls.iter().map(move |url| TrackerView {
                origin: view::origin(url),
                tier,
                last: None,
            })
        });
        Ok(listed.collect())
    }
}
