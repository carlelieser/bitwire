//! The store as the ledger's transactions tell it: each job's row and its
//! part's name, replayed from the writes the store took, never read from
//! the engine.

use super::det::HashMap;

use bw_core::ids::{JobId, ResourceId};
use bw_core::ports::{JobRecord, StateWrite};

/// What one transaction did to the list.
#[derive(Debug, Default)]
pub struct Landed {
    /// Jobs it took off the list, as they were just before.
    pub removed: Vec<(JobRecord, Option<String>)>,
    /// Jobs it put on the list that were not on it.
    pub added: Vec<JobRecord>,
    /// Jobs on the list it wrote again, as they are now.
    pub changed: Vec<JobRecord>,
}

#[derive(Default)]
pub struct Rows {
    pub jobs: HashMap<JobId, JobRecord>,
    /// Each job's resources, in the order first stored, with their names;
    /// the first is its part's.
    parts: HashMap<JobId, Vec<(ResourceId, String)>>,
}

impl Rows {
    pub fn apply(&mut self, writes: &[StateWrite]) -> Landed {
        let mut landed = Landed::default();
        for write in writes {
            self.apply_one(write, &mut landed);
        }
        landed
    }

    fn apply_one(&mut self, write: &StateWrite, landed: &mut Landed) {
        match write {
            StateWrite::PutJob(job) => {
                let job = (**job).clone();
                match self.jobs.insert(job.id, job.clone()) {
                    None => landed.added.push(job),
                    Some(_) => landed.changed.push(job),
                }
            }
            StateWrite::DeleteJob(id) => {
                let part = self.parts.remove(id).and_then(|parts| parts.into_iter().next());
                let part = part.map(|(_, name)| name);
                if let Some(job) = self.jobs.remove(id) {
                    landed.removed.push((job, part));
                }
            }
            StateWrite::PutResource(resource) => {
                let parts = self.parts.entry(resource.job).or_default();
                match parts.iter_mut().find(|(id, _)| *id == resource.id) {
                    Some(known) => known.1.clone_from(&resource.name),
                    None => parts.push((resource.id, resource.name.clone())),
                }
            }
            _ => {}
        }
    }

    pub fn get(&self, id: JobId) -> Option<&JobRecord> {
        self.jobs.get(&id)
    }

    pub fn part(&self, id: JobId) -> Option<&str> {
        let parts = self.parts.get(&id)?;
        parts.first().map(|(_, name)| name.as_str())
    }

    pub fn has(&self, id: JobId) -> bool {
        self.jobs.contains_key(&id)
    }
}
