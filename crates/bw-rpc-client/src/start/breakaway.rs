//! Starting the engine out of the client's job object on Windows where the
//! job allows it: a job without `JOB_OBJECT_LIMIT_BREAKAWAY_OK` refuses a
//! start that asks to break away with `ERROR_ACCESS_DENIED`, and the
//! engine is then started again in the job, which ends it when the job
//! ends (ARCHITECTURE §2).

use std::io;

/// `ERROR_ACCESS_DENIED`.
const REFUSED: i32 = 5;

/// Whether the engine was started out of the client's job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Job {
    Left,
    Kept,
}

/// Starts with `start`, asking it to break away first, and again without
/// once that alone is refused.
pub(super) fn out_of_job_where_allowed<T>(
    mut start: impl FnMut(Job) -> io::Result<T>,
) -> io::Result<(T, Job)> {
    match start(Job::Left) {
        Err(error) if error.raw_os_error() == Some(REFUSED) => {
            start(Job::Kept).map(|started| (started, Job::Kept))
        }
        started => started.map(|started| (started, Job::Left)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(answers: [io::Result<()>; 2]) -> (Vec<Job>, Result<Job, Option<i32>>) {
        let mut answers = answers.into_iter();
        let mut asked = Vec::new();
        let started = out_of_job_where_allowed(|job| {
            asked.push(job);
            answers.next().expect("at most two tries")
        });
        let started = started.map(|((), job)| job).map_err(|error| error.raw_os_error());
        (asked, started)
    }

    #[test]
    fn a_start_out_of_the_job_is_tried_first_and_kept() {
        let (asked, started) = tried([Ok(()), Ok(())]);

        assert_eq!(asked, [Job::Left]);
        assert_eq!(started, Ok(Job::Left));
    }

    #[test]
    fn a_job_that_forbids_breaking_away_keeps_the_engine() {
        let refused = io::Error::from_raw_os_error(REFUSED);
        let (asked, started) = tried([Err(refused), Ok(())]);

        assert_eq!(asked, [Job::Left, Job::Kept]);
        assert_eq!(started, Ok(Job::Kept));
    }

    #[test]
    fn another_failure_is_not_tried_again() {
        let missing = io::Error::from_raw_os_error(2);
        let (asked, started) = tried([Err(missing), Ok(())]);

        assert_eq!(asked, [Job::Left]);
        assert_eq!(started, Err(Some(2)));
    }

    #[test]
    fn a_refusal_without_breaking_away_is_the_start_failing() {
        let refused = || io::Error::from_raw_os_error(REFUSED);
        let (asked, started) = tried([Err(refused()), Err(refused())]);

        assert_eq!(asked, [Job::Left, Job::Kept]);
        assert_eq!(started, Err(Some(REFUSED)));
    }
}
