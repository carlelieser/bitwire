//! A query's members as a view takes them in whole, each kept as its key
//! as soon as it is read, so a reader in rounds holds one round's records
//! at a time. A job met twice, as a read in rounds can meet one on both
//! sides of its cursor, keeps its later read.

use std::collections::HashMap;

use bw_core::ids::JobId;

use crate::views::key::{Entry, Member, ViewSort};
use crate::views::selection::Facts;

/// The members read so far: each one's key under the sort they are read
/// for, and the facts of those the view has selected.
pub(crate) struct Keys {
    sort: ViewSort,
    pub(super) entries: HashMap<JobId, Entry>,
    pub(super) facts: HashMap<JobId, Facts>,
}

impl Keys {
    pub(crate) fn new(sort: ViewSort) -> Self {
        Self {
            sort,
            entries: HashMap::new(),
            facts: HashMap::new(),
        }
    }

    /// The keys of `members` under `sort`, with the facts of those
    /// `is_selected` picks.
    pub(super) fn of(sort: ViewSort, members: &[Member<'_>], is_selected: impl Fn(JobId) -> bool) -> Self {
        let mut keys = Self::new(sort);
        for member in members {
            keys.take(*member, is_selected(member.job.id));
        }
        keys
    }

    /// Takes `member` at its key now, in place of an earlier read of the
    /// same job, with its facts when it `is_selected`.
    pub(crate) fn take(&mut self, member: Member<'_>, is_selected: bool) {
        let id = member.job.id;
        self.entries.insert(id, Entry::of(self.sort, member));
        if is_selected {
            self.facts.insert(id, Facts::of(member.job));
        }
    }
}
