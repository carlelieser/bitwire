//! What the tray, its menu, and the Dock or taskbar show for the engine's
//! state (FEATURES §5 "Tray and menu bar").

use super::jobs::{Jobs, Tracked, file_of};
use super::limits::{self, Limits};
use super::plugins::{self, Listed};
use super::text;

/// Jobs listed in the menu, and finished ones in its submenu.
const LISTED: usize = 5;

/// The engine session, as the tray tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Starting,
    Connected,
    Restarting,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Idle,
    Downloading,
    Paused,
    Disconnected,
}

/// The sidebar view an item opens, by the key the window stores it under.
pub const DOWNLOADING_VIEW: &str = "state:downloading";
pub const COMPLETED_VIEW: &str = "state:completed";
pub const FAILED_VIEW: &str = "state:failed";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Show,
    ShowJob(String),
    ShowView(&'static str),
    /// Runs the action of a plugin that the token names.
    Plugin(String),
    Add,
    PauseAll,
    ResumeAll,
    OpenFile(String),
    RevealFile(String),
    Settings,
    /// Limits the downloads' speed to this many bytes per second; `None` removes the limit.
    SetLimit(Option<u64>),
    /// Opens the window that asks for a limit.
    CustomLimit,
    RestartEngine,
    Quit,
    StopAndQuit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// Text, or with an action, something to choose.
    Item {
        text: String,
        action: Option<Action>,
    },
    /// A choice among others, checked while it is the one in effect.
    Check {
        text: String,
        action: Option<Action>,
        is_checked: bool,
    },
    Submenu {
        text: String,
        entries: Vec<Entry>,
    },
    Separator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Normal,
    Paused,
    Error,
}

/// Progress for the Dock or taskbar; `None` in `Face` hides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub percent: u64,
    pub mood: Mood,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub glyph: Glyph,
    pub unseen_failures: usize,
    /// "↓ 24.3 MB/s" while something downloads.
    pub speed: Option<String>,
    pub status: String,
    pub menu: Vec<Entry>,
    pub progress: Option<Progress>,
}

/// What the tray knows of the engine apart from its jobs.
pub struct Engine<'a> {
    pub link: Link,
    pub limits: &'a Limits,
    pub plugins: &'a Listed,
}

/// `now` is in Unix seconds.
pub fn face(jobs: &Jobs, engine: &Engine, now: i64) -> Face {
    let link = engine.link;
    let downloading = if link == Link::Connected {
        jobs.downloading()
    } else {
        Vec::new()
    };
    let total = downloading.iter().map(|it| it.bytes_per_second).sum();
    let speed = (!downloading.is_empty()).then(|| text::speed(total, text::SIZE_BASE));
    let status = status(link, speed.as_deref(), downloading.len());
    Face {
        glyph: glyph(jobs, link, !downloading.is_empty()),
        unseen_failures: jobs.unseen_failures(),
        menu: menu(jobs, engine, &downloading, now, &status),
        progress: progress(jobs, &downloading),
        speed,
        status,
    }
}

/// Whether nothing runs or waits, and **Pause all** is why. Jobs paused one
/// by one don't count either way, since **Resume all** leaves them alone.
fn is_held(jobs: &Jobs) -> bool {
    !jobs.can_pause() && jobs.paused_by_all().next().is_some()
}

fn glyph(jobs: &Jobs, link: Link, is_downloading: bool) -> Glyph {
    match link {
        Link::Stopped => Glyph::Disconnected,
        _ if is_downloading => Glyph::Downloading,
        Link::Connected if is_held(jobs) => Glyph::Paused,
        _ => Glyph::Idle,
    }
}

fn status(link: Link, speed: Option<&str>, active: usize) -> String {
    match (link, speed) {
        (Link::Starting, _) => "Starting engine…".into(),
        (Link::Restarting, _) => "Restarting engine…".into(),
        (Link::Stopped, _) => "The engine stopped".into(),
        (Link::Connected, Some(speed)) => format!("{speed} · {active} active"),
        (Link::Connected, None) => "No active downloads".into(),
    }
}

fn menu(jobs: &Jobs, engine: &Engine, downloading: &[&Tracked], now: i64, status: &str) -> Vec<Entry> {
    let link = engine.link;
    let is_connected = link == Link::Connected;
    let mut menu = vec![label(status)];
    if link == Link::Stopped {
        menu.push(item("Restart engine", Action::RestartEngine));
    }
    menu.extend(downloading.iter().take(LISTED).map(|it| job_item(it)));
    if downloading.len() > LISTED {
        menu.push(item(
            &format!("{} more…", downloading.len() - LISTED),
            Action::ShowView(DOWNLOADING_VIEW),
        ));
    }
    menu.push(Entry::Separator);
    menu.push(when(is_connected, "Add download…", Action::Add));
    menu.push(if is_held(jobs) {
        when(is_connected, "Resume all", Action::ResumeAll)
    } else {
        when(is_connected && jobs.can_pause(), "Pause all", Action::PauseAll)
    });
    menu.push(limits::submenu(engine.limits, is_connected));
    menu.push(recent(jobs, now));
    menu.extend(plugins::submenu(engine.plugins, is_connected));
    menu.extend(failures(jobs.unseen_failures()));
    menu.push(Entry::Separator);
    menu.push(item("Open Bitwire", Action::Show));
    menu.push(item("Settings…", Action::Settings));
    menu.push(Entry::Separator);
    menu.push(item("Quit Bitwire", Action::Quit));
    if !downloading.is_empty() {
        menu.push(item("Stop downloads and quit", Action::StopAndQuit));
    }
    menu
}

fn job_item(tracked: &Tracked) -> Entry {
    let progress = text::progress(&tracked.job, tracked.bytes_per_second, text::SIZE_BASE);
    let name = text::short_name(&tracked.job.name);
    item(
        &format!("{name} — {progress}"),
        Action::ShowJob(tracked.job.id.clone()),
    )
}

fn recent(jobs: &Jobs, now: i64) -> Entry {
    let mut entries: Vec<_> = jobs
        .finished()
        .iter()
        .take(LISTED)
        .map(|job| {
            let ago = text::ago(job.completed_at.unwrap_or(now), now);
            // Another download replaced a replaced job's file: Open and Reveal would act on the new one.
            let has_file = file_of(job).is_some() && !job.file_replaced;
            Entry::Submenu {
                text: format!("{} · {ago}", text::short_name(&job.name)),
                entries: vec![
                    when(has_file, "Open", Action::OpenFile(job.id.clone())),
                    when(has_file, "Reveal", Action::RevealFile(job.id.clone())),
                ],
            }
        })
        .collect();
    if entries.is_empty() {
        entries.push(label("No recent downloads"));
    } else {
        entries.extend([
            Entry::Separator,
            item("Show all", Action::ShowView(COMPLETED_VIEW)),
        ]);
    }
    Entry::Submenu {
        text: "Recent downloads".into(),
        entries,
    }
}

fn failures(count: usize) -> Option<Entry> {
    let noun = if count == 1 { "download" } else { "downloads" };
    (count > 0).then(|| item(&format!("{count} failed {noun}"), Action::ShowView(FAILED_VIEW)))
}

/// The combined progress of the jobs with a known size: those downloading,
/// or else those **Pause all** holds.
fn progress(jobs: &Jobs, downloading: &[&Tracked]) -> Option<Progress> {
    let mut mood = Mood::Normal;
    let mut sizes: Vec<_> = downloading.iter().map(|it| &it.job).collect();
    if sizes.is_empty() && is_held(jobs) {
        mood = Mood::Paused;
        sizes = jobs.paused_by_all().collect();
    }
    if jobs.unseen_failures() > 0 {
        mood = Mood::Error;
    }
    let known = sizes
        .iter()
        .filter_map(|job| Some((job.completed_bytes, job.total_bytes?)));
    let (completed, total) = known.fold((0, 0), |sum: (u64, u64), job| {
        (sum.0.saturating_add(job.0), sum.1.saturating_add(job.1))
    });
    match (text::percent(completed, total), mood) {
        (Some(percent), _) => Some(Progress { percent, mood }),
        (None, Mood::Error) => Some(Progress { percent: 100, mood }),
        (None, _) => None,
    }
}

fn label(text: &str) -> Entry {
    Entry::Item {
        text: text.to_owned(),
        action: None,
    }
}

fn item(text: &str, action: Action) -> Entry {
    when(true, text, action)
}

/// An item that can only be chosen when `is_enabled`.
fn when(is_enabled: bool, text: &str, action: Action) -> Entry {
    Entry::Item {
        text: text.to_owned(),
        action: is_enabled.then_some(action),
    }
}
