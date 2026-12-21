//! What the activation of a job's notification carries, so that a run that
//! did not show it can act on it (ARCHITECTURE §13): the effect, as a verb
//! and the job's id.

use std::str::FromStr;

use bw_core::ids::JobId;

use super::content::Effect;

const OPEN: &str = "open";
const REVEAL: &str = "reveal";
const SHOW: &str = "show";

/// The verb and the job of an effect on one job; none for any other effect.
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

/// The effect `verb` names on `job`; none unless the verb is one of
/// Bitwire's and the job a job id as the engine writes it.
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
