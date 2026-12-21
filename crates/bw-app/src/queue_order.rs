//! The order queues are listed in (FEATURES §5 "Sidebar"): the default
//! queue first, then the others as the user arranged them.

use bw_core::ids::QueueId;
use bw_core::ports::{DomainEvent, QueueRecord, StateWrite};

use crate::{AppError, Engine};

/// Where [`Engine::move_queue`] puts a queue among the other user queues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuePlacement {
    Top,
    Bottom,
    Before(QueueId),
}

impl Engine {
    /// Moves a queue other than the default one; returns every queue in
    /// the new order.
    pub async fn move_queue(
        &self,
        id: QueueId,
        placement: QueuePlacement,
    ) -> Result<Vec<QueueRecord>, AppError> {
        if id == self.default_queue {
            return Err(AppError::InvalidInput(
                "the default queue is always listed first".to_owned(),
            ));
        }
        let guard = self.core.shared.queues.lock().await;
        let mut others = self.queues().await?;
        others.retain(|queue| queue.id != self.default_queue);
        let from = others
            .iter()
            .position(|queue| queue.id == id)
            .ok_or(AppError::UnknownQueue(id))?;
        let moved = others.remove(from);
        let to = self.slot(&others, placement, id)?;
        others.insert(to, moved);
        let changed = renumber(others);
        let jobs = &self.core.shared.jobs;
        jobs.commit(changed.iter().cloned().map(StateWrite::PutQueue).collect())
            .await?;
        drop(guard);
        for queue in &changed {
            jobs.events.publish(DomainEvent::QueueChanged { queue: queue.id });
        }
        self.queues().await
    }

    /// One past the highest position, so a new queue lists last.
    pub(crate) async fn next_position(&self) -> Result<i64, AppError> {
        let queues = self.core.shared.jobs.state.queues().await?;
        let highest = queues.iter().map(|queue| queue.position).max();
        Ok(highest.map_or(0, |position| position.saturating_add(1)))
    }

    /// The index in `others` that `placement` names.
    fn slot(
        &self,
        others: &[QueueRecord],
        placement: QueuePlacement,
        id: QueueId,
    ) -> Result<usize, AppError> {
        match placement {
            QueuePlacement::Top => Ok(0),
            QueuePlacement::Bottom => Ok(others.len()),
            QueuePlacement::Before(target) if target == id => Err(AppError::InvalidInput(
                "a queue cannot move before itself".to_owned(),
            )),
            QueuePlacement::Before(target) if target == self.default_queue => Err(AppError::InvalidInput(
                "no queue moves before the default queue".to_owned(),
            )),
            QueuePlacement::Before(target) => others
                .iter()
                .position(|queue| queue.id == target)
                .ok_or(AppError::UnknownQueue(target)),
        }
    }
}

/// Numbers the queues from 1, after the default queue a new database
/// gives 0; returns those whose position changed.
fn renumber(queues: Vec<QueueRecord>) -> Vec<QueueRecord> {
    let mut changed = Vec::new();
    for (index, mut queue) in queues.into_iter().enumerate() {
        let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
        if queue.position != position {
            queue.position = position;
            changed.push(queue);
        }
    }
    changed
}
