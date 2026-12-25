//! The effect of a job's notification as a verb and the job's id, so a run
//! that did not show it can act on it (ARCHITECTURE §13).

use std::str::FromStr;

use bw_core::ids::JobId;

use super::content::Effect;

const OPEN: &str = "open";
const REVEAL: &str = "reveal";
const SHOW: &str = "show";

pub fn words_of(effect: &Effect) -> Option<(&'static str, &str)> {
    match effect {
        Effect::OpenJob { id } => Some((OPEN, id)),
        Effect::RevealJob { id } => Some((REVEAL, id)),
        Effect::ShowJobs { ids } => match ids.as_slice() {
            [id] => Some((SHOW, id)),
            _ => None,
        },
        Effect::Add { .. } => None,
    }
}

pub fn effect_of(verb: &str, job: &str) -> Option<Effect> {
    let parsed = JobId::from_str(job).ok()?;
    if parsed.to_string() != job {
        return None;
    }
    let id = job.to_owned();
    match verb {
        OPEN => Some(Effect::OpenJob { id }),
        REVEAL => Some(Effect::RevealJob { id }),
        SHOW => Some(Effect::ShowJobs { ids: vec![id] }),
        _ => None,
    }
}
