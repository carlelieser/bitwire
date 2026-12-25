//! The named jobs are read by their primary key and the search tested on
//! each row's words: FTS5 answers a prefix term only by merging its whole
//! doclist, so a lookup by rowid would cost that merge for each job.

use bw_core::ports::{JobMatch, JobOrder, SortBy};
use bw_core::search::SearchText;
use rusqlite::types::Value;

use super::order::Reading;
use super::{Conditions, PageRead, conditions};

/// The row's words hold no space and the index splits only at spaces, so
/// this matches `"word"*` in `jobs_fts`.
const WORD_OF_ROW: &str = "instr(' ' || bw_search_words(name, input), ?) > 0";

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

/// By id the primary key holds them in order, so nothing is sorted.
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
