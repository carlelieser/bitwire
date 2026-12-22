//! The bytes of one attempt that failed a content digest, and what a
//! failure on any of them again decides (ARCHITECTURE §7.6). The budget
//! follows the bytes, not the range a digest happens to cover, so a split,
//! a racer or a handover that asks for them in other ranges does not earn
//! them another fetch.

use std::ops::Range;

use bw_core::checksum::{Algorithm, Digest};

use super::content_check::Mismatch;

/// What a connection does with a response that failed its digest.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Drop its bytes and fetch them again.
    Refetch,
    /// Keep its bytes: the job already ignores the digest.
    Ignore,
    /// The same bytes failed it the same way twice, so the digest looks
    /// wrong; whether the job may ignore it depends on its checksums.
    SameTwice,
    /// Drop its bytes and fail the job.
    Fail,
}

/// Each range that failed, with the digest it failed and what it hashed to.
#[derive(Debug, Default)]
pub(super) struct FailedBytes(Vec<(Range<u64>, Algorithm, Digest)>);

impl FailedBytes {
    /// What `mismatch` decides: bytes none of which failed before are
    /// fetched again, and kept as failed; the same range hashing as before
    /// in the same algorithm is the same bytes twice; any other failure on
    /// bytes that failed before fails the job.
    pub fn judge(&mut self, mismatch: &Mismatch) -> Verdict {
        let overlaps =
            |covers: &Range<u64>| covers.start < mismatch.covers.end && mismatch.covers.start < covers.end;
        let Some((covers, algorithm, actual)) = self.0.iter().find(|(covers, ..)| overlaps(covers)) else {
            let failed = (
                mismatch.covers.clone(),
                mismatch.algorithm.clone(),
                mismatch.actual.clone(),
            );
            self.0.push(failed);
            return Verdict::Refetch;
        };
        let is_same_range = *covers == mismatch.covers && *algorithm == mismatch.algorithm;
        if is_same_range && *actual == mismatch.actual {
            Verdict::SameTwice
        } else {
            Verdict::Fail
        }
    }
}

#[cfg(test)]
mod tests {
    use bw_testkit::fakes::{FNV1A_32, FNV1A_64};

    use super::*;

    fn failed(covers: Range<u64>, actual: u8) -> Mismatch {
        Mismatch {
            covers,
            algorithm: FNV1A_32.clone(),
            expected: Digest::from_bytes(vec![0; 4]),
            actual: Digest::from_bytes(vec![actual; 4]),
        }
    }

    #[test]
    fn bytes_failing_for_the_first_time_are_fetched_again() {
        let mut bytes = FailedBytes::default();

        assert_eq!(bytes.judge(&failed(0..40, 1)), Verdict::Refetch);
        assert_eq!(
            bytes.judge(&failed(40..80, 2)),
            Verdict::Refetch,
            "touching, not overlapping"
        );
    }

    #[test]
    fn the_same_range_hashing_as_before_is_the_same_bytes_twice() {
        let mut bytes = FailedBytes::default();
        bytes.judge(&failed(0..40, 1));

        assert_eq!(bytes.judge(&failed(0..40, 1)), Verdict::SameTwice);
        assert_eq!(bytes.judge(&failed(0..40, 2)), Verdict::Fail, "other bytes");
    }

    #[test]
    fn any_other_range_over_failed_bytes_fails_the_job() {
        let mut bytes = FailedBytes::default();
        bytes.judge(&failed(10..40, 1));

        assert_eq!(bytes.judge(&failed(0..20, 1)), Verdict::Fail, "partly over them");
        assert_eq!(bytes.judge(&failed(20..30, 1)), Verdict::Fail, "inside them");
        assert_eq!(bytes.judge(&failed(0..80, 1)), Verdict::Fail, "around them");
    }

    #[test]
    fn the_same_range_in_another_algorithm_fails_the_job() {
        let mut bytes = FailedBytes::default();
        bytes.judge(&failed(0..40, 1));
        let other = Mismatch {
            algorithm: FNV1A_64.clone(),
            ..failed(0..40, 1)
        };

        assert_eq!(bytes.judge(&other), Verdict::Fail);
    }
}
