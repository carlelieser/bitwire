//! A list of more ids than one statement binds is read [`IDS_MOST`] ids at
//! a time: each part reads its own page, and the parts' pages merge into
//! the one page of the whole list, in the order asked for. A count is the
//! sum of the parts'. SQLite refuses a statement with more variables than
//! its limit (32,766 here, 999 at the least), and the list is the
//! caller's (#471).

use std::collections::HashSet;

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobOrder};

use super::page::Sorted;

/// Ids per statement, as `by_ids` reads them: well under SQLite's least
/// limit on variables.
const IDS_MOST: usize = 500;

/// A read item with the place it holds in its page.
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

/// `filter` with the ids it names [`IDS_MOST`] at a time, each once;
/// `None` when they fit one statement, whole.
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

/// The first `limit` of the pages `read` from each part, in `order`.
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
