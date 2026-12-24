//! What a command that changes several jobs prints: a line for each job
//! it changed, an `error:` line for each input that failed, and, when
//! some did, how many went through (FEATURES F-5.2 *Conventions*, Partial
//! failure).

use bw_core::api::job::JobView;
use bw_core::api::select::{SkipReason, SkippedJob};

use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::prefix::short;
use crate::state::StateName;

#[derive(Clone, Copy)]
pub struct Verb {
    pub method: &'static str,
    /// `Paused`, as a line starts.
    pub done: &'static str,
    /// `paused`, as an error says what could not be.
    pub participle: &'static str,
}

pub struct Report {
    verb: Verb,
    total: usize,
    lines: Vec<String>,
    failures: Vec<Failure>,
}

impl Report {
    pub fn new(verb: Verb, total: usize, failures: Vec<Failure>) -> Self {
        Self {
            verb,
            total,
            lines: Vec::new(),
            failures,
        }
    }

    /// `Paused 01HF8Q2K big.iso`, with the id as it is printed.
    pub fn done(&mut self, job: &JobView, id: &str) {
        self.lines.push(format!("{} {id} {}", self.verb.done, job.name));
    }

    /// A job the engine left as it was.
    pub fn skipped(&mut self, job: Option<&JobView>, skip: &SkippedJob) {
        let id = job.map_or_else(|| skip.id.clone(), printed);
        let state = job.map_or_else(String::new, |job| StateName::of(job.state).text());
        let participle = self.verb.participle;
        let message = match skip.reason {
            SkipReason::Gone => format!("{id} is gone"),
            SkipReason::NotAllowed => format!("{id} can't be {participle} while {state}"),
            SkipReason::StateChanged => format!("{id} changed state, so it stays"),
            SkipReason::Failed => format!("{id} wasn't {participle}: the engine could not keep it"),
        };
        self.failures.push(Failure::new(exit::FAILURE, message));
    }

    /// A job that went off the list but whose data the disk would not let go.
    pub fn kept(&mut self, job: &JobView) {
        let message = format!("{} was removed, but its data stays where it was", printed(job));
        self.failures.push(Failure::new(exit::FAILURE, message));
    }

    /// One input that failed is that failure; several inputs print what went
    /// through, then the failures and the count, exit `1`. `json` is the
    /// result printed instead of the lines.
    pub fn finish(mut self, json: Option<String>) -> Result<Printed, Failure> {
        if self.failures.is_empty() {
            return Ok(json.unwrap_or_else(|| self.lines.join("\n")).into());
        }
        if self.total == 1 {
            return Err(self.failures.remove(0));
        }
        let done = self.total - self.failures.len();
        Ok(Printed {
            out: json.unwrap_or_else(|| self.lines.join("\n")),
            errors: self.failures.into_iter().map(|failure| failure.message).collect(),
            notice: Some(format!("{} {done} of {}.", self.verb.done, self.total)),
            code: exit::FAILURE,
        })
    }
}

/// The id of a job read by `resolve_job`, at the length that names it.
pub fn printed(job: &JobView) -> String {
    short(&job.id, job.id_prefix_length)
}
