use bw_core::bounded::Label;
use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason};
use bw_core::ports::{DiskFull, JobRecord};

use crate::engine::Shared;
use crate::jobs::Change;

pub(crate) async fn pause(shared: &Shared, id: JobId) {
    let shortfall = shortfall(shared, id).await;
    paused(shared, id, shortfall).await;
}

/// No room needed is given: the engine can't know what the store needs.
pub(crate) async fn pause_for_store(shared: &Shared, id: JobId) {
    let full = DiskFull::data_folder(shared.jobs.data_volume().await);
    paused(shared, id, Some(full)).await;
}

async fn paused(shared: &Shared, id: JobId, full: Option<DiskFull>) {
    let change = Change {
        event: Event::Pause(PauseReason::DiskFull),
        command: "job actor",
        edit: move |job: &mut JobRecord| job.errors.disk_full = full,
        extra: Vec::new(),
        notes: Vec::new(),
    };
    drop(shared.jobs.apply_or_hold(id, change).await);
}

async fn shortfall(shared: &Shared, id: JobId) -> Option<DiskFull> {
    let job = shared.jobs.get(id).await.ok()?;
    let settings = shared.settings.get();
    let folder = job.placement.directory.as_ref().unwrap_or(&settings.default_dir);
    let space = shared.storage.free_space(folder).await.ok()?;
    // A torrent also needs room for its part store to grow.
    let store = crate::torrent::store_bound(shared, id).await;
    let needed_bytes = job
        .content
        .total_bytes
        .map(|total| total.saturating_sub(job.content.completed_bytes) + store)
        .map(|remaining| remaining.saturating_sub(space.available_bytes))
        .filter(|needed| *needed > 0);
    Some(DiskFull::on(Label::cut(space.volume), needed_bytes))
}
