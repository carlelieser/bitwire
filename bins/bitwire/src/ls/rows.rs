//! The list holds no live speed, so `SPEED` and `ETA` read `-`.

use bw_core::api::job::JobView;
use bw_core::job::JobState;

use crate::prefix::short;
use crate::state::StateName;
use crate::table::{Align, Cell, Color, Column, Table};
use crate::units::iec;

const NAME: usize = 1;
const UNKNOWN: &str = "-";

pub fn table(jobs: &[JobView]) -> Table {
    let column = |title, align| Column { title, align };
    let mut table = Table::new(
        vec![
            column("ID", Align::Left),
            column("NAME", Align::Left),
            column("SIZE", Align::Right),
            column("PROGRESS", Align::Right),
            column("SPEED", Align::Right),
            column("ETA", Align::Right),
            column("STATE", Align::Left),
        ],
        NAME,
    );
    for job in jobs {
        table.push(row(job));
    }
    table
}

fn row(job: &JobView) -> Vec<Cell> {
    let state = StateName::of(job.state);
    let name = if job.is_private {
        format!("{} [private]", job.name)
    } else {
        job.name.clone()
    };
    vec![
        Cell::plain(short(&job.id, job.id_prefix_length)),
        Cell::plain(name),
        Cell::plain(job.total_bytes.map_or(UNKNOWN.to_owned(), iec)),
        Cell::plain(progress(job)),
        Cell::plain(UNKNOWN),
        Cell::plain(UNKNOWN),
        Cell::colored(state.text(), color_of(job.state)),
    ]
}

fn progress(job: &JobView) -> String {
    match job.total_bytes {
        Some(0) | None => UNKNOWN.to_owned(),
        Some(total) => {
            let done = u128::from(job.completed_bytes.min(total)) * 100 / u128::from(total);
            format!("{done}%")
        }
    }
}

fn color_of(state: JobState) -> Option<Color> {
    match state {
        JobState::Failed => Some(Color::Red),
        JobState::Complete => Some(Color::Green),
        JobState::Paused => Some(Color::Yellow),
        _ => None,
    }
}
