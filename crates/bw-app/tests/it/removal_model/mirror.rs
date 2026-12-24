//! A client that only listens to events: the list it shows, each job as
//! the feed would send it when its event went out, which is the store as
//! the ledger has it at that point. It lists afresh as it connects to a
//! new process.

use super::det::HashMap;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord};

use super::truth::Rows;

/// What a client shows of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub state: State,
    pub name: String,
    pub queue: QueueId,
    pub category: String,
}

impl View {
    pub fn of(job: &JobRecord) -> Self {
        Self {
            state: job.state,
            name: job.name.clone(),
            queue: job.queue,
            category: job.category.clone(),
        }
    }
}

#[derive(Default)]
pub struct Mirror {
    pub listed: HashMap<JobId, View>,
}

impl Mirror {
    /// Lists afresh, as a client that connects.
    pub fn connect(&mut self, rows: &Rows) {
        self.listed = rows.jobs.values().map(|job| (job.id, View::of(job))).collect();
    }

    /// Takes `event` as the feed sends it, with the store as `rows` has it.
    pub fn take(&mut self, event: &DomainEvent, rows: &Rows) -> Result<(), String> {
        match event {
            DomainEvent::JobAdded { job, .. } => {
                let view = rows.get(*job).map(View::of);
                let view = view.ok_or(format!("events: {job} added, and the store has no such job"))?;
                match self.listed.insert(*job, view) {
                    Some(_) => Err(format!("events: {job} added while listed")),
                    None => Ok(()),
                }
            }
            DomainEvent::JobRemoved { job } => {
                if rows.has(*job) {
                    return Err(format!("events: {job} removed, and the store still has it"));
                }
                match self.listed.remove(job) {
                    Some(_) => Ok(()),
                    None => Err(format!("events: {job} removed while not listed")),
                }
            }
            // The feed sends the job as it is when the event goes out.
            DomainEvent::JobState { job, .. } | DomainEvent::JobUpdated { job, .. } => {
                match self.listed.contains_key(job) {
                    true => {
                        self.refresh(*job, rows);
                        Ok(())
                    }
                    false => Err(format!("events: {job} changed while not listed")),
                }
            }
            _ => Ok(()),
        }
    }

    fn refresh(&mut self, job: JobId, rows: &Rows) {
        if let (Some(view), Some(row)) = (self.listed.get_mut(&job), rows.get(job)) {
            *view = View::of(row);
        }
    }

    /// The first way the list the events give differs from the store's.
    pub fn differs(&self, rows: &Rows) -> Option<String> {
        if let Some(job) = rows.jobs.keys().find(|job| !self.listed.contains_key(job)) {
            return Some(format!("events: {job} is listed, and no event added it"));
        }
        if let Some(job) = self.listed.keys().find(|job| !rows.has(**job)) {
            return Some(format!("events: {job} is gone, and no event removed it"));
        }
        let stale = rows
            .jobs
            .values()
            .find(|job| self.listed.get(&job.id) != Some(&View::of(job)));
        stale.map(|job| {
            let shown = self.listed.get(&job.id);
            format!(
                "events show {} as {shown:?}; the list has {:?}",
                job.id,
                View::of(job)
            )
        })
    }
}
