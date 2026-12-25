//! SQLite refuses a statement with more variables than its limit (999 at
//! the least), and the list is the caller's, so it is read in parts whose
//! pages merge.

use std::collections::HashSet;

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobOrder};

use super::page::Sorted;

/// Well under SQLite's least limit on variables.
const IDS_MOST: usize = 500;

pub trait Placed {
    fn place(&self, direction: Direction) -> JobCursor;
}

impl Placed for Sorted {
    fn place(&self, direction: Direction) -> JobCursor {
        JobCursor {
            id: self.job.id,
            key: self.key.clone(),
            direction,
        }
    }
}

impl Placed for JobCursor {
    fn place(&self, _: Direction) -> JobCursor {
        self.clone()
    }
}

pub fn parts(filter: &JobMatch) -> Option<Vec<JobMatch>> {
    if filter.ids.len() <= IDS_MOST {
        return None;
    }
    let mut seen = HashSet::with_capacity(filter.ids.len());
    let ids: Vec<_> = filter
        .ids
        .iter()
        .filter(|id| seen.insert(**id))
        .copied()
        .collect();
    let part = |ids: &[JobId]| JobMatch {
        ids: ids.to_vec(),
        ..filter.clone()
    };
    Some(ids.chunks(IDS_MOST).map(part).collect())
}

pub fn merged<T: Placed>(pages: Vec<Vec<T>>, order: JobOrder, limit: usize) -> Vec<T> {
    let mut items: Vec<T> = pages.into_iter().flatten().collect();
    items.sort_by(|left, right| {
        order
            .place(&left.place(order.direction), &right.place(order.direction))
            .expect("keys of one SortBy")
    });
    items.truncate(limit);
    items
}
