//! The jobs a command line names, and the references that named none.

use bw_core::api::job::JobView;

use crate::connect::Session;
use crate::exit;
use crate::failure::Failure;
use crate::reference::resolve_job;

pub struct Named {
    /// Each job once, in the order the references first named it.
    pub jobs: Vec<JobView>,
    pub failures: Vec<Failure>,
}

/// Resolves every reference; one that fails is that input's failure, and an
/// engine that cannot be reached ends the command.
pub async fn resolve_all(session: &mut Session, texts: &[String]) -> Result<Named, Failure> {
    let mut named = Named {
        jobs: Vec::new(),
        failures: Vec::new(),
    };
    for text in texts {
        match resolve_job(session, text).await {
            Ok(job) if named.jobs.iter().all(|seen| seen.id != job.id) => named.jobs.push(job),
            Ok(_) => {}
            Err(failure) if failure.code == exit::ENGINE_UNAVAILABLE => return Err(failure),
            Err(failure) => named.failures.push(failure),
        }
    }
    Ok(named)
}
