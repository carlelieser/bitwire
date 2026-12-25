//! A page as a list shows it: read one past its limit, as a walked page
//! reads, to learn whether more follow; the cursor after its last item at
//! the key the store sorted it at; and its total, read in the same
//! transaction so the two agree.

use bw_core::ports::{JobCursor, JobPage, JobQuery, JobRecord};
use rusqlite::Connection;

use super::apart::Placed;
use super::page;
use super::{Conditions, count, ids, walk};

type Read<T> = fn(&Connection, &Conditions, &JobQuery) -> rusqlite::Result<Vec<T>>;

pub fn list_jobs(connection: &mut Connection, query: &JobQuery) -> rusqlite::Result<JobPage<JobRecord>> {
    let page = listed(connection, query, page::read)?;
    Ok(JobPage {
        items: page.items.into_iter().map(|sorted| sorted.job).collect(),
        next: page.next,
        total: page.total,
    })
}

/// As [`list_jobs`], each job as its id and the key it sorted at; it reads
/// no job row past the order's index and the filters' columns.
pub fn list_job_ids(connection: &mut Connection, query: &JobQuery) -> rusqlite::Result<JobPage<JobCursor>> {
    listed(connection, query, ids::read)
}

fn listed<T: Placed>(
    connection: &mut Connection,
    query: &JobQuery,
    read: Read<T>,
) -> rusqlite::Result<JobPage<T>> {
    let one_more = JobQuery {
        limit: query.limit.saturating_add(1),
        ..query.clone()
    };
    let transaction = connection.transaction()?;
    let mut items = walk::find_with(&transaction, &one_more, read)?;
    let total = match query.has_total() {
        true => Some(count(&transaction, &query.filter)?),
        false => None,
    };
    transaction.commit()?;
    let has_more = items.len() > query.limit;
    items.truncate(query.limit);
    let next = items
        .last()
        .filter(|_| has_more)
        .map(|last| last.place(query.order.direction));
    Ok(JobPage { items, next, total })
}
