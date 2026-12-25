//! Puts a `Face` on the screen: the icon, its menu, and Dock or taskbar
//! progress. Only what changed is touched.

use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Theme, WebviewWindow};

use super::face::{Entry, Face, Glyph, Mood, Progress};
use super::{glyph, menu};
use crate::window;

type Icon = (Glyph, bool, [u8; 3]);

pub struct Shown {
    icon: TrayIcon,
    menu: menu::Drawn,
    drawn: Option<Icon>,
    tooltip: String,
    title: Option<String>,
    progress: Option<Progress>,
    failures: usize,
}

impl Shown {
    /// Starts with the rows of the first `entries` the tray shows: GNOME's
    /// AppIndicator host doesn't fetch a later layout into a menu it can't open (#527).
    pub fn new(app: &AppHandle, entries: &[Entry]) -> tauri::Result<Self> {
        let menu = menu::Drawn::new(app, entries)?;
        let icon = TrayIconBuilder::new()
            .menu(&menu.menu())
            .show_menu_on_left_click(cfg!(target_os = "macos"))
            .on_tray_icon_event(|icon, event| on_click(icon.app_handle(), &event))
            .build(app)?;
        Ok(Self {
            icon,
            menu,
            drawn: None,
            tooltip: String::new(),
            title: None,
            progress: None,
            failures: 0,
        })
    }

    pub fn update(&mut self, app: &AppHandle, face: &Face, shows_speed: bool) -> tauri::Result<()> {
        self.update_icon(app, face)?;
        if !self.menu.rewrite(&face.menu)? {
            self.menu = menu::Drawn::new(app, &face.menu)?;
            self.icon.set_menu(Some(self.menu.menu()))?;
        }
        let tooltip = format!("Bitwire — {}", face.status);
        if self.tooltip != tooltip {
            self.icon.set_tooltip(Some(&tooltip))?;
            self.tooltip = tooltip;
        }
        let title = face
            .speed
            .clone()
            .filter(|_| shows_speed && cfg!(target_os = "macos"));
        if self.title != title {
            self.icon.set_title(Some(title.as_deref().unwrap_or_default()))?;
            self.title = title;
        }
        match window::main(app) {
            Some(window) => self.update_window(&window, face),
            None => Ok(()),
        }
    }

    fn update_icon(&mut self, app: &AppHandle, face: &Face) -> tauri::Result<()> {
        let wanted = (face.glyph, face.unseen_failures > 0, color(app));
        if self.drawn != Some(wanted) {
            let pixels = glyph::draw(wanted.0, wanted.1, wanted.2);
            let image = Image::new_owned(pixels, glyph::SIZE, glyph::SIZE);
            // macOS colors a template icon to suit the menu bar.
            if cfg!(target_os = "macos") {
                self.icon.set_icon_templated(Some(image))?;
            } else {
                self.icon.set_icon(Some(image))?;
            }
            self.drawn = Some(wanted);
        }
        Ok(())
    }

    /// The Dock tile and the taskbar button belong to the main window.
    fn update_window(&mut self, window: &WebviewWindow, face: &Face) -> tauri::Result<()> {
        let progress = face.progress.filter(has_bar);
        if self.progress != progress {
            window.set_progress_bar(bar(progress))?;
            self.progress = progress;
        }
        if self.failures != face.unseen_failures {
            badge(window, face.unseen_failures)?;
            self.failures = face.unseen_failures;
        }
        Ok(())
    }
}

/// Windows and Linux: the icon shows and hides the main window. On macOS a
/// click opens the menu.
fn on_click(app: &AppHandle, event: &TrayIconEvent) {
    let is_click = matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    );
    if is_click && !cfg!(target_os = "macos") {
        window::toggle(app);
    }
}

/// `ink` from DESIGN §3 for the desktop's theme.
fn color(app: &AppHandle) -> [u8; 3] {
    let theme = window::main(app).and_then(|window| window.theme().ok());
    match theme {
        _ if cfg!(target_os = "macos") => [0, 0, 0],
        Some(Theme::Light) => [0x14, 0x18, 0x17],
        _ => [0xe7, 0xec, 0xea],
    }
}

/// The taskbar shows every mood, the Dock only downloads under way, and
/// Linux desktops have no common place for it.
fn has_bar(progress: &Progress) -> bool {
    if cfg!(target_os = "macos") {
        return progress.mood == Mood::Normal;
    }
    cfg!(windows)
}

fn bar(progress: Option<Progress>) -> ProgressBarState {
    let status = match progress.map(|progress| progress.mood) {
        None => ProgressBarStatus::None,
        Some(Mood::Normal) => ProgressBarStatus::Normal,
        Some(Mood::Paused) => ProgressBarStatus::Paused,
        Some(Mood::Error) => ProgressBarStatus::Error,
    };
    ProgressBarState {
        status: Some(status),
        progress: progress.map(|progress| progress.percent),
    }
}

#[cfg(target_os = "macos")]
fn badge(window: &WebviewWindow, failures: usize) -> tauri::Result<()> {
    let count = i64::try_from(failures).ok().filter(|count| *count > 0);
    window.set_badge_count(count)
}

#[cfg(windows)]
fn badge(window: &WebviewWindow, failures: usize) -> tauri::Result<()> {
    const DANGER: [u8; 3] = [0xb3, 0x26, 0x1e];
    let dot = Image::new_owned(glyph::dot(DANGER), glyph::SIZE, glyph::SIZE);
    window.set_overlay_icon((failures > 0).then_some(dot))
}

#[cfg(not(any(windows, target_os = "macos")))]
#[allow(clippy::unnecessary_wraps)]
fn badge(_window: &WebviewWindow, _failures: usize) -> tauri::Result<()> {
    Ok(())
}
