//! The sealed row's layout. The ciphertext column starts with a header: the
//! format version, the id of the key the row is sealed under, and the
//! context's revision, which the associated data binds with the job id, so
//! a row opens only for its own job and revision, under its own key, and a
//! format this engine does not know is told apart from damage.

use bw_core::ids::JobId;

use super::key::KeyId;

/// The format this engine writes. Version 1 named no key; none was released.
pub(super) const VERSION: u8 = 2;
/// Separates request-context rows from anything else sealed under the key.
const DOMAIN: &[u8] = b"bitwire/request-context";
const LEN: usize = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Header {
    pub version: u8,
    pub key: KeyId,
    pub revision: u32,
}

/// Why a column does not hold a header this engine reads.
pub(super) enum Unknown {
    Damaged,
    Newer,
    Older,
}

impl Header {
    pub fn current(key: KeyId, revision: u32) -> Self {
        Self {
            version: VERSION,
            key,
            revision,
        }
    }

    pub fn to_bytes(self) -> [u8; LEN] {
        let mut bytes = [0; LEN];
        bytes[0] = self.version;
        bytes[1..17].copy_from_slice(&self.key.0);
        bytes[17..].copy_from_slice(&self.revision.to_be_bytes());
        bytes
    }

    /// The header and the ciphertext after it.
    pub fn split(column: &[u8]) -> Result<(Self, &[u8]), Unknown> {
        match column.first().copied() {
            None => return Err(Unknown::Damaged),
            Some(version) if version > VERSION => return Err(Unknown::Newer),
            Some(version) if version < VERSION => return Err(Unknown::Older),
            Some(_) => {}
        }
        let (header, ciphertext) = column.split_first_chunk::<LEN>().ok_or(Unknown::Damaged)?;
        let (key, revision) = (&header[1..17], &header[17..]);
        let header = Self {
            version: header[0],
            key: KeyId(key.try_into().expect("16 bytes")),
            revision: u32::from_be_bytes(revision.try_into().expect("4 bytes")),
        };
        Ok((header, ciphertext))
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
