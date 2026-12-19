//! How the tray writes sizes, times, and names, as the job list does
//! (`apps/ui/src/jobs/format.ts`).

use bw_core::api::job::JobView;

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
/// Menus grow as wide as their longest item.
const NAME_WIDTH: usize = 40;

/// Sizes follow the OS: decimal on macOS, binary on Windows and Linux.
pub const SIZE_BASE: u64 = if cfg!(target_os = "macos") { 1000 } else { 1024 };

#[allow(clippy::cast_precision_loss)]
pub fn size(bytes: u64, base: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= base as f64 && unit + 1 < UNITS.len() {
        value /= base as f64;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn speed(bytes_per_second: u64, base: u64) -> String {
    format!("↓ {}/s", size(bytes_per_second, base))
}

/// Whole percent, rounded down so 100% means finished.
pub fn percent(completed: u64, total: u64) -> Option<u64> {
    let percent = u128::from(completed) * 100 / u128::from(total).max(1);
    (total > 0).then(|| u64::try_from(percent).unwrap_or(100).min(100))
}

/// "42% · 3 min", with what is known of it.
pub fn progress(job: &JobView, bytes_per_second: u64, base: u64) -> String {
    let Some(total) = job.total_bytes.filter(|total| *total > 0) else {
        return size(job.completed_bytes, base);
    };
    let percent = percent(job.completed_bytes, total).unwrap_or_default();
    match total
        .saturating_sub(job.completed_bytes)
        .checked_div(bytes_per_second)
    {
        Some(seconds) => format!("{percent}% · {}", time_left(seconds)),
        None => format!("{percent}%"),
    }
}

fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    match (seconds, minutes) {
        (..60, _) => "<1 min".into(),
        (_, ..60) => format!("{minutes} min"),
        (_, ..1_440) => format!("{} h {} min", minutes / 60, minutes % 60),
        _ => format!("{} d {} h", minutes / 1_440, minutes / 60 % 24),
    }
}

/// "12 min ago". Both times are Unix seconds.
pub fn ago(at: i64, now: i64) -> String {
    match now.saturating_sub(at) {
        ..60 => "Just now".into(),
        elapsed @ ..3_600 => format!("{} min ago", elapsed / 60),
        elapsed @ ..86_400 => format!("{} h ago", elapsed / 3_600),
        elapsed => format!("{} d ago", elapsed / 86_400),
    }
}

/// A long name with its middle left out, so the extension stays visible.
pub fn short_name(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    if letters.len() <= NAME_WIDTH {
        return name.to_owned();
    }
    let tail = NAME_WIDTH / 3;
    let head = NAME_WIDTH - tail - 1;
    let start: String = letters[..head].iter().collect();
    let end: String = letters[letters.len() - tail..].iter().collect();
    format!("{start}…{end}")
}
