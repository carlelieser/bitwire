//! The pause a full disk causes, with what the detail pane needs to say
//! which volume ran out and by how much.

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason};
use bw_core::ports::{DiskFull, JobRecord};

use crate::engine::Shared;
use crate::jobs::Change;

/// Pauses the job with `disk_full`, keeping what is known of the shortfall.
pub(crate) async fn pause(shared: &Shared, id: JobId) {
    let shortfall = shortfall(shared, id).await;
    let change = Change {
        event: Event::Pause(PauseReason::DiskFull),
        command: "job actor",
        edit: move |job: &mut JobRecord| job.disk_full = shortfall,
        extra: Vec::new(),
    };
    drop(shared.jobs.apply_change(id, change).await);
}

/// Absent when the job's size or the volume's room cannot be read, and
/// when the volume turns out to have enough after all.
async fn shortfall(shared: &Shared, id: JobId) -> Option<DiskFull> {
    let job = shared.jobs.get(id).await.ok()?;
    let remaining = job.total_bytes?.saturating_sub(job.completed_bytes);
    let settings = shared.settings.get();
    let folder = job.directory.as_ref().unwrap_or(&settings.default_dir);
    let space = shared.storage.free_space(folder).await.ok()?;
    let needed_bytes = remaining.saturating_sub(space.available_bytes);
    (needed_bytes > 0).then_some(DiskFull {
        volume: space.volume,
        needed_bytes,
    })
}
