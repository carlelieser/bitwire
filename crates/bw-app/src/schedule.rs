//! Starting the jobs the scheduler admits (ARCHITECTURE §6.1), each on a
//! task of its own.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::scheduler::{admit, holds_slot};
use tokio::sync::{mpsc, watch};

use crate::AppError;
use crate::actor;
use crate::engine::{Core, Running};

/// Starts admitted jobs whenever something may have freed or filled a slot.
pub(crate) async fn on_kick(core: Weak<Core>, mut kicks: mpsc::UnboundedReceiver<()>) {
    while kicks.recv().await.is_some() {
        while kicks.try_recv().is_ok() {}
        let Some(core) = core.upgrade() else {
            return;
        };
        // A failed read leaves jobs queued; the next kick tries again.
        drop(schedule(&core).await);
    }
}

async fn schedule(core: &Arc<Core>) -> Result<(), AppError> {
    let state = &core.shared.jobs.state;
    let (queues, stored) = (state.queues().await?, state.jobs(None).await?);
    // A held job is scheduled by its held state, which the store lacks.
    let mut jobs = core.shared.jobs.overlaid(stored);
    // A job being removed is passed over, so the slot goes to the next.
    jobs.retain(|job| holds_slot(job.state) || !core.shared.jobs.is_being_removed(job.id));
    for id in admit(&queues, &jobs) {
        if core.is_stopping.load(Ordering::SeqCst) {
            break;
        }
        // A run that is still letting go of its part kicks again as it ends.
        if core.lock_running().contains_key(&id) {
            continue;
        }
        if core
            .shared
            .jobs
            .apply(id, Event::SlotGranted, "schedule")
            .await
            .is_ok()
        {
            spawn(core, id);
        }
    }
    Ok(())
}

fn spawn(core: &Arc<Core>, id: JobId) {
    let (stop, stops) = watch::channel(None);
    let task_core = Arc::clone(core);
    let mut running = core.lock_running();
    // Checked under the lock `Engine::stop` drains, so no job slips past it;
    // the job stays as granted, and the next start queues it again.
    if core.is_stopping.load(Ordering::SeqCst) {
        return;
    }
    let task = tokio::spawn(async move {
        actor::run(&task_core.shared, id, stops).await;
        task_core.take_running(id);
        task_core.activity.send_replace(());
        task_core.kick();
    });
    running.insert(id, Running { stop, task });
    core.activity.send_replace(());
}
