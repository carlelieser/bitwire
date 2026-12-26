//! The default queue prints first, as `queue.list` lists them.

use bw_core::api::queue::QueueView;

use crate::home::Home;
use crate::table::{Align, Cell, Column, Table};
use crate::units::speed;

/// The column that gives way when the rows are wider than the terminal.
const FOLDER: usize = 3;
const UNKNOWN: &str = "-";

pub fn table(queues: &[QueueView], home: &Home) -> Table {
    let column = |title, align| Column { title, align };
    let mut table = Table::new(
        vec![
            column("NAME", Align::Left),
            column("AT ONCE", Align::Right),
            column("LIMIT", Align::Right),
            column("FOLDER", Align::Left),
            column("STATE", Align::Left),
        ],
        FOLDER,
    );
    for queue in queues {
        table.push(row(queue, home));
    }
    table
}

fn row(queue: &QueueView, home: &Home) -> Vec<Cell> {
    vec![
        Cell::plain(queue.name.clone()),
        Cell::plain(queue.max_active.to_string()),
        Cell::plain(speed(queue.download_limit)),
        Cell::plain(folder(queue, home)),
        Cell::plain(state(queue)),
    ]
}

/// The folder its downloads take when they have none of their own, `~`-written.
fn folder(queue: &QueueView, home: &Home) -> String {
    queue
        .directory
        .as_deref()
        .map_or_else(|| UNKNOWN.to_owned(), |dir| home.shown(dir))
}

fn state(queue: &QueueView) -> String {
    if queue.is_paused {
        "paused".to_owned()
    } else {
        UNKNOWN.to_owned()
    }
}
