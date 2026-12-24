//! The conditions of a list of ids (at most 1,000 on the wire) or of an id
//! prefix: the named jobs are read by their primary key, the prefix as a
//! range of it, and the search is tested on each
//! row's words, so the search's other matches, however many, are never
//! read. FTS5 answers a prefix term only by merging its whole doclist, so
//! a lookup of the index by rowid costs that merge for each named job.

use bw_core::ports::{JobMatch, JobOrder, SortBy};
use bw_core::search::SearchText;
use rusqlite::types::Value;

use super::order::Reading;
use super::{Conditions, PageRead, conditions};

/// One search word, with a space before it, starts a word of the row's
/// own search words, the ones `jobs_fts` holds for it: as `"word"*` there,
/// since the words hold no space and the index splits only at spaces.
const WORD_OF_ROW: &str = "instr(' ' || bw_search_words(name, input), ?) > 0";

/// Whether `filter` names jobs by their ids, or by the start of them.
pub fn is_named(filter: &JobMatch) -> bool {
    !filter.ids.is_empty() || filter.id_prefix.is_some()
}

pub fn conditions_of(filter: &JobMatch) -> Conditions {
    let mut conditions = conditions(filter, None);
    if !filter.ids.is_empty() {
        let marks = vec!["?"; filter.ids.len()].join(", ");
        let ids = filter.ids.iter().map(|id| Value::from(id.to_string()));
        conditions.push((format!("id IN ({marks})"), ids.collect()));
    }
    if let Some(prefix) = &filter.id_prefix {
        let bounds = [prefix.first(), prefix.last()].map(Value::from);
        conditions.push(("id >= ? AND id <= ?".to_owned(), bounds.to_vec()));
    }
    let words = filter.text.as_ref().map_or(&[][..], SearchText::words);
    for word in words {
        conditions.add(WORD_OF_ROW, format!(" {word}"));
    }
    conditions
}

/// A page of the named jobs, read by their primary key and sorted; by id
/// that key holds them in order, so nothing is sorted. It never walks.
pub fn page(filter: &JobMatch, order: JobOrder) -> PageRead {
    let reading = match order.by {
        SortBy::Id => Reading::Indexed,
        _ => Reading::Sorted,
    };
    PageRead {
        conditions: Conditions {
            reading,
            ..conditions_of(filter)
        },
        is_walked: false,
    }
}
