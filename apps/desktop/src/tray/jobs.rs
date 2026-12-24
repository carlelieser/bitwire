//! The jobs the tray shows, kept current from engine events.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bw_core::api::Request;
use bw_core::api::events::{JobEvent, JobRemovedEvent, JobStateEvent, ProgressEvent};
use bw_core::api::job::{JobState, JobView, PausedReason};
use serde::de::DeserializeOwned;

use super::inputs::Inputs;

/// Finished jobs kept, so the menu stays full when some are removed.
const KEPT_FINISHED: usize = 50;

#[derive(Clone, Debug)]
pub struct Tracked {
    pub job: JobView,
    /// 0 unless bytes are arriving.
    pub bytes_per_second: u64,
    /// Counts up each time a job starts, so the latest starts are the highest.
    started: u64,
}

#[derive(Default)]
pub struct Jobs {
    unfinished: HashMap<String, Tracked>,
    /// Latest first.
    finished: Vec<JobView>,
    /// Failed jobs the main window has not shown yet.
    unseen: HashSet<String>,
    starts: u64,
    /// Of every job, failed ones too.
    inputs: Inputs,
}

/// What an event asks of the one who passed it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    Done,
    /// Events were missed: load every job again.
    Reload,
}

pub fn is_downloading(job: &JobView) -> bool {
    use JobState::{Active, PostProcessing, Resolving, Starting, Verifying};
    matches!(
        job.state,
        Starting | Resolving | Active | Verifying | PostProcessing
    )
}

/// Where a finished job's file is.
pub fn file_of(job: &JobView) -> Option<PathBuf> {
    Some(PathBuf::from(job.directory.as_ref()?).join(&job.name))
}

impl Jobs {
    /// Replaces every job. A job that was unfinished before and has failed
    /// meanwhile counts as a new failure.
    pub fn load(&mut self, jobs: Vec<JobView>) {
        let before = std::mem::take(self);
        self.starts = before.starts;
        for job in jobs {
            let is_unseen = job.state == JobState::Failed
                && (before.unseen.contains(&job.id) || before.unfinished.contains_key(&job.id));
            if is_unseen {
                self.unseen.insert(job.id.clone());
            }
            self.put(job);
        }
    }

    /// Applies one engine notification; others than job events change nothing.
    pub fn apply(&mut self, event: &Request) -> Applied {
        match event.method.as_str() {
            "events.resync" => return Applied::Reload,
            "job.added" | "job.updated" => {
                if let Some(event) = params::<JobEvent>(event) {
                    self.put(event.job);
                }
            }
            "job.state" => {
                if let Some(event) = params::<JobStateEvent>(event) {
                    self.change_state(event);
                }
            }
            "job.removed" => {
                if let Some(event) = params::<JobRemovedEvent>(event) {
                    self.remove(&event.id);
                }
            }
            "job.progress" => {
                if let Some(event) = params::<ProgressEvent>(event) {
                    self.progress(event);
                }
            }
            _ => {}
        }
        Applied::Done
    }

    /// The downloading jobs, most recently started first.
    pub fn downloading(&self) -> Vec<&Tracked> {
        let mut jobs: Vec<_> = self
            .unfinished
            .values()
            .filter(|it| is_downloading(&it.job))
            .collect();
        jobs.sort_by_key(|it| std::cmp::Reverse(it.started));
        jobs
    }

    /// Finished jobs, latest first.
    pub fn finished(&self) -> &[JobView] {
        &self.finished
    }

    /// Whether **Pause all** would pause anything.
    pub fn can_pause(&self) -> bool {
        self.unfinished
            .values()
            .any(|it| it.job.state != JobState::Paused)
    }

    /// Jobs that **Resume all** would resume.
    pub fn paused_by_all(&self) -> impl Iterator<Item = &JobView> {
        self.unfinished
            .values()
            .map(|it| &it.job)
            .filter(|job| job.paused_reason == Some(PausedReason::All))
    }

    pub fn unseen_failures(&self) -> usize {
        self.unseen.len()
    }

    /// The ids of the failures not seen yet.
    pub fn unseen_ids(&self) -> &HashSet<String> {
        &self.unseen
    }

    /// Whether a job has `input`.
    pub fn has_input(&self, input: &str) -> bool {
        self.inputs.contains(input)
    }

    /// Seeds the failures remembered from before the app quit. The first
    /// [`Jobs::load`] drops those whose job is gone or no longer failed.
    pub fn restore_unseen(&mut self, ids: HashSet<String>) {
        self.unseen = ids;
    }

    /// The main window shows the failures.
    pub fn mark_seen(&mut self) {
        self.unseen.clear();
    }

    fn put(&mut self, job: JobView) {
        self.inputs.put(&job.id, &job.input);
        let previous = self.unfinished.remove(&job.id);
        self.finished.retain(|finished| finished.id != job.id);
        match job.state {
            JobState::Failed => {}
            JobState::Complete => self.finish(job),
            _ => self.track(job, previous),
        }
    }

    fn track(&mut self, job: JobView, previous: Option<Tracked>) {
        let running = previous.filter(|it| is_downloading(&it.job) && is_downloading(&job));
        let (bytes_per_second, started) = match running {
            Some(it) => (it.bytes_per_second, it.started),
            None => {
                self.starts += 1;
                (0, self.starts)
            }
        };
        let tracked = Tracked {
            job,
            bytes_per_second,
            started,
        };
        self.unfinished.insert(tracked.job.id.clone(), tracked);
    }

    fn finish(&mut self, job: JobView) {
        let at = self
            .finished
            .partition_point(|other| other.completed_at > job.completed_at);
        self.finished.insert(at, job);
        self.finished.truncate(KEPT_FINISHED);
    }

    fn change_state(&mut self, event: JobStateEvent) {
        // A job that is gone has no row to change; `job.removed` follows.
        let Some(view) = event.view else {
            return;
        };
        if event.current == JobState::Failed {
            self.unseen.insert(event.id);
        } else {
            self.unseen.remove(&event.id);
        }
        self.put(view);
    }

    fn remove(&mut self, id: &str) {
        self.inputs.remove(id);
        self.unfinished.remove(id);
        self.unseen.remove(id);
        self.finished.retain(|job| job.id != id);
    }

    fn progress(&mut self, event: ProgressEvent) {
        for moved in event.jobs {
            if let Some(tracked) = self.unfinished.get_mut(&moved.id) {
                tracked.job.completed_bytes = moved.completed_bytes;
                tracked.job.total_bytes = moved.total_bytes.or(tracked.job.total_bytes);
                tracked.bytes_per_second = moved.bytes_per_second;
            }
        }
    }
}

/// `None` for an event this build does not understand; the next load of
/// every job makes up for it.
fn params<Event: DeserializeOwned>(event: &Request) -> Option<Event> {
    serde_json::from_value(event.params.clone()).ok()
}
