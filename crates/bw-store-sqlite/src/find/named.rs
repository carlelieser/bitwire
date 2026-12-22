//! The conditions of a list of ids (at most 1,000 on the wire): the named
//! jobs are read by their primary key and the search is tested on each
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

pub fn conditions_of(filter: &JobMatch) -> Conditions {
    let mut conditions = conditions(filter, None);
    let marks = vec!["?"; filter.ids.len()].join(", ");
    let ids = filter.ids.iter().map(|id| Value::from(id.to_string()));
    conditions.push((format!("id IN ({marks})"), ids.collect()));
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
