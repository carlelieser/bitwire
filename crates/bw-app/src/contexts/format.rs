//! The sealed row's layout. The ciphertext column starts with a header, the
//! format version and the context's revision, which the associated data
//! binds with the job id, so a row opens only for its own job and revision
//! and a format this engine does not know is told apart from damage.

use bw_core::ids::JobId;

/// The format this engine writes.
pub(super) const VERSION: u8 = 1;
/// Separates request-context rows from anything else sealed under the key.
const DOMAIN: &[u8] = b"bitwire/request-context";
const LEN: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Header {
    pub version: u8,
    pub revision: u32,
}

impl Header {
    pub fn current(revision: u32) -> Self {
        Self {
            version: VERSION,
            revision,
        }
    }

    pub fn to_bytes(self) -> [u8; LEN] {
        let [a, b, c, d] = self.revision.to_be_bytes();
        [self.version, a, b, c, d]
    }

    /// The header and the ciphertext after it, or `None` for a column too
    /// short to hold one.
    pub fn split(column: &[u8]) -> Option<(Self, &[u8])> {
        let (header, ciphertext) = column.split_first_chunk::<LEN>()?;
        let [version, revision @ ..] = *header;
        let header = Self {
            version,
            revision: u32::from_be_bytes(revision),
        };
        Some((header, ciphertext))
    }

    /// The associated data: the domain, the header, and the job id.
    pub fn aad(self, job: JobId) -> Vec<u8> {
        let mut aad = DOMAIN.to_vec();
        aad.push(0);
        aad.extend_from_slice(&self.to_bytes());
        aad.extend_from_slice(job.to_string().as_bytes());
        aad
    }
}
