//! The replies of the calls beside removal and Undo: an add takes a name
//! no job on the list or held by Undo has, and the name a link gives when
//! nothing has it; a stop ends its process.

use std::path::PathBuf;
use std::time::Duration;

use bw_app::AppError;
use bw_core::ports::JobRecord;

use super::calls::{Kind, Reply};
use super::oracle::{Adding, Oracle};
use super::spec;
use crate::support::folder;

pub fn answered(
    oracle: &mut Oracle,
    (n, kind): (usize, Kind),
    reply: Reply,
    now: Duration,
) -> Result<(), String> {
    let adding = oracle.adding.remove(&n);
    match (kind, reply) {
        (Kind::Add(_), Reply::Added(outcome)) => match (adding, *outcome) {
            (Some(adding), Ok(job)) => added(oracle, (&adding, &job), now),
            (None, Ok(_)) => Err(format!("add {n} never began")),
            (_, Err(_)) => Ok(()),
        },
        (Kind::Clips(is_on), Reply::Patched(outcome)) => {
            oracle.has_clips = outcome.is_ok().then_some(is_on);
            Ok(())
        }
        (Kind::PauseAll, Reply::PausedAll(paused)) => oracle.paused_all(n, &paused),
        (Kind::Update { job, is_marked }, Reply::Updated(updated)) => match *updated {
            // A job a removal marks refuses the update before its fields.
            Err(AppError::NotAllowed { .. }) => {
                oracle.coverage.count("update refused");
                Ok(())
            }
            other if is_marked => Err(format!(
                "an update of {job}, which a removal marks, answered {other:?}"
            )),
            Err(AppError::Category(_) | AppError::UnknownJob(_)) => Ok(()),
            other => Err(format!("an update of {job} to no category answered {other:?}")),
        },
        (Kind::Stop, Reply::Stopped) => stopped(oracle, n),
        _ => Ok(()),
    }
}

/// A stop returns once every transfer ended, so none of their calls to
/// the disk still waits at a gate; a second stop returns with the first.
fn stopped(oracle: &mut Oracle, n: usize) -> Result<(), String> {
    let is_transfers = |(name, _): &(&str, PathBuf)| matches!(*name, "finalize" | "read_at");
    let is_waiting = oracle.held_parts.iter().any(is_transfers) || super::invariants::is_part_held(oracle);
    if is_waiting {
        return Err(format!(
            "stop {n} returned while a transfer's call to the disk waits"
        ));
    }
    oracle.coverage.count("stop");
    Ok(())
}

/// The name a link gives a file, before anything has it.
pub fn plain(link: &str) -> PathBuf {
    folder().join(link.rsplit('/').next().unwrap_or_default())
}

fn added(oracle: &mut Oracle, (adding, job): (&Adding, &JobRecord), now: Duration) -> Result<(), String> {
    let path = spec::path_in(job, &job.name);
    let held = oracle.surely_held(now);
    if let Some(one) = held
        .iter()
        .find(|one| oracle.fold(&one.file()) == oracle.fold(&path))
    {
        return Err(format!(
            "an add took {}, the name of {}, which Undo holds",
            job.name,
            one.id()
        ));
    }
    let is_settled = !adding.is_disturbed && adding.began == now;
    let is_free = is_settled && !oracle.is_name_maybe_taken(&adding.wanted, Some(job.id), now);
    if is_free && path != adding.wanted {
        let wanted = adding.wanted.display();
        return Err(format!(
            "an add named its job {}, and {wanted} was free",
            job.name
        ));
    }
    oracle.coverage.count("added again");
    if path != adding.wanted {
        oracle.coverage.count("names clash");
    }
    Ok(())
}
