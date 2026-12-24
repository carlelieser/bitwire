//! The start of a job id, as `job.list`'s `idPrefix` names it (ARCHITECTURE
//! §9.2): the ULID text is sorted, so the ids that start with a prefix are
//! a range of it.

use std::fmt;

use crate::ids::JobId;

/// The characters of a ULID: Crockford base32, which has no `I`, `L`, `O`,
/// or `U`.
const CROCKFORD: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const ID_LEN: usize = 26;

/// The shortest prefix `job.list` takes.
pub const MIN_ID_PREFIX: usize = 4;

/// How many leading characters of `id` tell it apart from the ids
/// before and after it in the primary key's order: one more than the
/// longer of its common prefixes with them. Those two neighbours are the
/// closest ids in either direction, so no other id shares a longer one.
pub fn distinguishing_length(id: &str, neighbours: [Option<&str>; 2]) -> usize {
    let shared = |other: &str| {
        id.chars()
            .zip(other.chars())
            .take_while(|(left, right)| left == right)
            .count()
    };
    neighbours.into_iter().flatten().map(shared).max().unwrap_or(0) + 1
}

/// A prefix of 4 to 26 characters of a job id, in upper case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdPrefix(String);

/// A text that is not an [`IdPrefix`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdPrefixError;

impl fmt::Display for IdPrefixError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "idPrefix must be {MIN_ID_PREFIX} to {ID_LEN} characters of 0-9 and A-Z without I, L, O, and U"
        )
    }
}

impl std::error::Error for IdPrefixError {}

impl IdPrefix {
    /// `text` in upper case, if it is a prefix of some job id.
    pub fn parse(text: &str) -> Result<Self, IdPrefixError> {
        let upper = text.to_ascii_uppercase();
        let is_long_enough = (MIN_ID_PREFIX..=ID_LEN).contains(&upper.len());
        if is_long_enough && upper.chars().all(|symbol| CROCKFORD.contains(symbol)) {
            Ok(Self(upper))
        } else {
            Err(IdPrefixError)
        }
    }

    /// The first id text the prefix covers.
    pub fn first(&self) -> String {
        format!("{:0<ID_LEN$}", self.0)
    }

    /// The last id text the prefix covers.
    pub fn last(&self) -> String {
        format!("{:Z<ID_LEN$}", self.0)
    }

    pub fn matches(&self, id: &JobId) -> bool {
        id.to_string().starts_with(&self.0)
    }
}
