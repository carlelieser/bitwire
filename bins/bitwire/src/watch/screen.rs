//! The screen `watch` draws: a header, the job table, a status line, and the
//! footer's key hints. Every line is a plain string, so the view is tested on
//! its own, without a terminal.

use bw_core::api::job::JobView;
use bw_core::job::JobState;

use crate::prefix::short;
use crate::state::StateName;
use crate::table::{Align, Cell, Color, Column, Layout, Table};
use crate::units;

use super::{Mode, Sort, Watch, is_active};

const NAME: usize = 2;
const UNKNOWN: &str = "-";

/// The marker column, then the `ls` columns.
fn columns() -> Vec<Column> {
    let column = |title, align| Column { title, align };
    vec![
        column("", Align::Left),
        column("ID", Align::Left),
        column("NAME", Align::Left),
        column("SIZE", Align::Right),
        column("PROGRESS", Align::Right),
        column("SPEED", Align::Right),
        column("ETA", Align::Right),
        column("STATE", Align::Left),
    ]
}

/// The whole screen: the header, then the table or the help overlay, then the
/// footer. Each string is one row of the terminal, `width` columns wide.
pub fn render(watch: &Watch, width: usize, is_color: bool) -> Vec<String> {
    let layout = Layout {
        width: Some(width),
        is_color,
    };
    let mut lines = vec![header(watch)];
    if watch.mode == Mode::Help {
        lines.extend(help());
    } else {
        lines.extend(table(watch, layout));
        lines.extend(status(watch));
    }
    lines.push(footer());
    lines
}

fn header(watch: &Watch) -> String {
    if watch.disconnected {
        return "Engine disconnected, reconnecting…".to_owned();
    }
    format!(
        "{} active · {} · limit {}",
        watch.active_count(),
        units::speed(Some(watch.total_rate())),
        units::speed(watch.limit)
    )
}

fn table(watch: &Watch, layout: Layout) -> Vec<String> {
    let shown = watch.displayed();
    if shown.is_empty() {
        return vec!["No downloads.".to_owned()];
    }
    let mut table = Table::new(columns(), NAME);
    for (index, job) in shown.iter().enumerate() {
        table.push(row(job, watch.rate_of(job), index == watch.selected));
    }
    table.render(layout).lines().map(str::to_owned).collect()
}

fn row(job: &JobView, rate: u64, selected: bool) -> Vec<Cell> {
    let state = StateName::of(job.state);
    vec![
        Cell::plain(if selected { "▸" } else { " " }),
        Cell::plain(short(&job.id, job.id_prefix_length)),
        Cell::plain(job.name.clone()),
        Cell::plain(job.total_bytes.map_or_else(|| UNKNOWN.to_owned(), units::iec)),
        Cell::plain(share(job)),
        Cell::plain(speed_of(job, rate)),
        Cell::plain(eta_of(job, rate)),
        Cell::colored(state.text(), color_of(job.state)),
    ]
}

fn share(job: &JobView) -> String {
    match job.total_bytes {
        Some(0) | None => UNKNOWN.to_owned(),
        Some(total) => {
            let done = u128::from(job.completed_bytes.min(total)) * 100 / u128::from(total);
            format!("{done}%")
        }
    }
}

fn speed_of(job: &JobView, rate: u64) -> String {
    if is_active(job) && rate > 0 {
        units::speed(Some(rate))
    } else {
        UNKNOWN.to_owned()
    }
}

fn eta_of(job: &JobView, rate: u64) -> String {
    if !is_active(job) || rate == 0 {
        return UNKNOWN.to_owned();
    }
    match job.total_bytes {
        Some(total) if total > job.completed_bytes => units::elapsed((total - job.completed_bytes) / rate),
        _ => UNKNOWN.to_owned(),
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

/// The line for what the screen is doing: the filter being typed, the removal
/// awaiting its word, and the column `s` settled on.
fn status(watch: &Watch) -> Vec<String> {
    let mut lines = Vec::new();
    match watch.mode {
        Mode::Filtering => lines.push(format!("filter: {}", watch.filter)),
        Mode::Confirming => {
            if let Some(name) = watch.confirming.as_deref().and_then(|id| name_of(watch, id)) {
                lines.push(format!("remove {name}? [y/N]"));
            }
        }
        _ => {}
    }
    if watch.sort != Sort::Queue {
        lines.push(format!("sort: {}", watch.sort.name()));
    }
    lines
}

fn name_of(watch: &Watch, id: &str) -> Option<String> {
    watch
        .jobs
        .iter()
        .find(|job| job.id == id)
        .map(|job| job.name.clone())
}

fn footer() -> String {
    "↑↓/jk select  p pause/resume  r retry  d remove  / filter  s sort  ? help  q quit".to_owned()
}

fn help() -> Vec<String> {
    vec![
        "↑ ↓ or j k    select".to_owned(),
        "p             pause or resume".to_owned(),
        "r             retry".to_owned(),
        "d             remove, after asking".to_owned(),
        "/             filter by name".to_owned(),
        "s             cycle the sort".to_owned(),
        "q             quit".to_owned(),
    ]
}
