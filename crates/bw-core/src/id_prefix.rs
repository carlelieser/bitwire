use std::fmt;

use crate::ids::JobId;

const CROCKFORD: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const ID_LEN: usize = 26;

pub const MIN_ID_PREFIX: usize = 4;

/// The neighbours are the closest ids either way, so no other id shares a longer prefix.
pub fn distinguishing_length(id: &str, neighbours: [Option<&str>; 2]) -> usize {
    let shared = |other: &str| {
        id.chars()
            .zip(other.chars())
            .take_while(|(left, right)| left == right)
            .count()
    };
    neighbours.into_iter().flatten().map(shared).max().unwrap_or(0) + 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdPrefix(String);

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
    pub fn parse(text: &str) -> Result<Self, IdPrefixError> {
        let upper = text.to_ascii_uppercase();
        let is_long_enough = (MIN_ID_PREFIX..=ID_LEN).contains(&upper.len());
        if is_long_enough && upper.chars().all(|symbol| CROCKFORD.contains(symbol)) {
            Ok(Self(upper))
        } else {
            Err(IdPrefixError)
        }
    }

    pub fn first(&self) -> String {
        format!("{:0<ID_LEN$}", self.0)
    }

    pub fn last(&self) -> String {
        format!("{:Z<ID_LEN$}", self.0)
    }

    pub fn matches(&self, id: &JobId) -> bool {
        id.to_string().starts_with(&self.0)
    }
}
