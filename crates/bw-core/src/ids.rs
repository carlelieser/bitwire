//! Identifiers. Entity ids are ULIDs; generating them needs a clock and
//! randomness, so new ids are minted outside the core and passed in.

use std::fmt;
use std::str::FromStr;

use ulid::Ulid;

/// A malformed id string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdError {
    pub input: String,
}

impl fmt::Display for IdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid id {:?}: expected a 26-character ULID",
            self.input
        )
    }
}

impl std::error::Error for IdError {}

macro_rules! ulid_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Ulid);

        impl $name {
            /// Builds an id from a millisecond timestamp and 80 random bits.
            pub const fn from_parts(unix_millis: u64, random: u128) -> Self {
                Self(Ulid::from_parts(unix_millis, random))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, formatter)
            }
        }

        impl FromStr for $name {
            type Err = IdError;

            fn from_str(input: &str) -> Result<Self, Self::Err> {
                Ulid::from_string(input).map(Self).map_err(|_| IdError { input: input.to_owned() })
            }
        }
    };
}

ulid_id!(
    /// A job.
    JobId
);
ulid_id!(
    /// A queue.
    QueueId
);
ulid_id!(
    /// A resource of a job.
    ResourceId
);
ulid_id!(
    /// A source of a resource.
    SourceId
);
ulid_id!(
    /// A `job.remove` that Undo can still take back.
    RemovalId
);

/// The id an adapter registers under, such as `http` or `plugin:<id>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdapterId(String);

impl AdapterId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AdapterId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
