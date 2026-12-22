//! The jobs the find module's tests read, and the queries they ask.

use bw_core::ids::QueueId;
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SortBy};
use bw_core::search::SearchText;
use rusqlite::Connection;

use super::FEW_MATCHES;

pub const COMMON_QUEUE: QueueId = QueueId::from_parts(1, 1);
pub const RARE_QUEUE: QueueId = QueueId::from_parts(1, 2);

/// Twice `FEW_MATCHES` jobs and one more: all `complete` in the common
/// queue and category and named `common`, but for ten `paused` and ten
/// `failed` ones, ten in the rare queue and category, and one named `rare`. Positions repeat and go negative:
/// `(x * 7) % 13 - 4`.
pub fn filled(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO queues (id, name, max_active) VALUES ('{COMMON_QUEUE}', 'Common', 3), ('{RARE_QUEUE}', 'Rare', 3);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x < 2 * {FEW_MATCHES})
             INSERT INTO jobs (id, queue_id, name, input, state, created_at, total_bytes, category, position)
             SELECT printf('%026d', x), iif(x < 10, '{RARE_QUEUE}', '{COMMON_QUEUE}'),
                 iif(x = 0, 'rare', 'common'), 'https://example.com/',
                 CASE WHEN x < 10 THEN 'paused:user' WHEN x < 20 THEN 'failed:network' ELSE 'complete' END, x, x,
                 iif(x < 10, 'rare', 'other'), (x * 7) % 13 - 4
             FROM n;"
        ))
        .expect("fill");
}

pub fn first_page(filter: JobMatch, order: JobOrder) -> JobQuery {
    JobQuery {
        filter,
        order,
        after: None,
        limit: 101,
    }
}

pub fn by(by: SortBy, direction: Direction) -> JobOrder {
    JobOrder { by, direction }
}

pub fn text(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    }
}

pub fn states(states: &[JobState]) -> JobMatch {
    JobMatch {
        states: states.to_vec(),
        ..JobMatch::default()
    }
}

pub fn category(category: &str) -> JobMatch {
    JobMatch {
        category: Some(category.to_owned()),
        ..JobMatch::default()
    }
}

pub fn queue(queue: QueueId) -> JobMatch {
    JobMatch {
        queue: Some(queue),
        ..JobMatch::default()
    }
}
