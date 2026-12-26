//! The one progress line `get` draws: the name, the share done, the bar,
//! the sizes, the rate, and the time left, each part left out when it is
//! not known.

use bw_core::api::job::JobView;

use crate::units;

/// The bar's cells; its last is a half block when the share passes a
/// cell's middle.
const CELLS: usize = 13;

/// `big.iso  42% ██████▌░░░░░░  1.9/4.4 GiB  24.3 MiB/s  ETA 2m`.
pub fn of(view: &JobView, rate: u64) -> String {
    let mut line = view.name.clone();
    match view.total_bytes {
        Some(total) => {
            line.push_str(&share_of(view.completed_bytes, total));
            if rate > 0 {
                line.push_str(&speed_and_eta(view.completed_bytes, total, rate));
            }
        }
        None => {
            line.push_str(&format!("  {}", units::iec(view.completed_bytes)));
            if rate > 0 {
                line.push_str(&format!("  {}", units::speed(Some(rate))));
            }
        }
    }
    line
}

/// `  42% ██████▌░░░░░░  1.9/4.4 GiB`.
fn share_of(done: u64, total: u64) -> String {
    let percent = percent_of(done, total);
    format!("  {percent}% {}  {}", bar(percent), units::pair(done, total))
}

/// `  24.3 MiB/s  ETA 2m`, and no time left once the file is whole.
fn speed_and_eta(done: u64, total: u64, rate: u64) -> String {
    let mut text = format!("  {}", units::speed(Some(rate)));
    if done < total {
        text.push_str(&format!("  ETA {}", left(total - done, rate)));
    }
    text
}

/// The share done, floored, and never above 100.
fn percent_of(done: u64, total: u64) -> u64 {
    if total == 0 {
        return 100;
    }
    (done.min(total).saturating_mul(100) / total).min(100)
}

fn bar(percent: u64) -> String {
    let scaled = percent * CELLS as u64;
    let full = usize::try_from(scaled / 100).unwrap_or(CELLS);
    let mut cells = "█".repeat(full);
    if scaled % 100 >= 50 {
        cells.push('▌');
    }
    cells.push_str(&"░".repeat(CELLS - cells.chars().count()));
    cells
}

/// The time left at this rate, rounded up to the minute it passes.
fn left(remaining: u64, rate: u64) -> String {
    let seconds = remaining.div_ceil(rate);
    if seconds < 60 {
        return format!("{seconds}s");
    }
    if seconds < 3600 {
        return format!("{}m", seconds.div_ceil(60));
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600).div_ceil(60);
    match minutes {
        0 => format!("{hours}h"),
        _ => format!("{hours}h {minutes}m"),
    }
}

/// Seconds as `3m 12s`, the time a download took.
pub fn elapsed(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    if seconds < 3600 {
        return format!("{}m {}s", seconds / 60, seconds % 60);
    }
    format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
}

#[cfg(test)]
mod tests {
    use bw_core::api::job::JobView;
    use bw_core::ids::{JobId, QueueId};
    use bw_core::locator::Locator;
    use bw_core::ports::JobRecord;

    use super::*;

    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;

    fn view(done: u64, total: Option<u64>) -> JobView {
        let input = Locator::parse("https://example.com/big.iso").expect("a URL");
        let mut record = JobRecord::queued(JobId::from_parts(1, 1), QueueId::from_parts(1, 1), input);
        record.name = "big.iso".to_owned();
        let mut view = JobView::new(&record, |_| true);
        view.completed_bytes = done;
        view.total_bytes = total;
        view
    }

    #[test]
    fn the_line_shows_the_share_the_sizes_the_rate_and_the_time_left() {
        let line = of(&view(2 * GIB, Some(4 * GIB)), 24 * MIB);
        assert_eq!(
            line,
            "big.iso  50% ██████▌░░░░░░  2.0/4.0 GiB  24.0 MiB/s  ETA 2m"
        );
    }

    #[test]
    fn a_size_not_known_leaves_out_its_share_and_its_time() {
        assert_eq!(of(&view(MIB, None), 0), "big.iso  1.0 MiB");
        assert_eq!(of(&view(MIB, None), MIB), "big.iso  1.0 MiB  1.0 MiB/s");
    }

    #[test]
    fn the_bar_fills_by_the_share_and_ends_half_when_it_passes_a_middle() {
        assert!(bar(0).starts_with('░') && !bar(0).contains('█'));
        assert_eq!(bar(100), "█".repeat(CELLS));
        assert!(bar(4).contains('▌'), "4% of 13 cells passes a middle");
        assert!(!bar(3).contains('▌'), "3% does not");
    }

    #[test]
    fn times_read_as_minutes_and_seconds() {
        assert_eq!(elapsed(12), "12s");
        assert_eq!(elapsed(192), "3m 12s");
        assert_eq!(elapsed(3720), "1h 2m");
        assert_eq!(left(90 * MIB, MIB), "2m");
        assert_eq!(left(30 * MIB, MIB), "30s");
    }
}
