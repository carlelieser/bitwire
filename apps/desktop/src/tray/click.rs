//! What a click on the icon does on each system (FEATURES §5.1, "Icon input").

use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    MacOs,
    Linux,
    Windows,
}

impl System {
    /// The system this build runs on. Other Unix desktops use the Linux tray.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clicks {
    /// A left click opens the menu.
    pub menu_on_left_click: bool,
    /// A left click shows or hides the main window.
    pub toggles: bool,
}

/// On Linux the icon is menu-only: GNOME's AppIndicator host never sends a
/// single click to an icon that has a menu (#567).
#[must_use]
pub const fn clicks(system: System) -> Clicks {
    match system {
        System::MacOs | System::Linux => Clicks {
            menu_on_left_click: true,
            toggles: false,
        },
        System::Windows => Clicks {
            menu_on_left_click: false,
            toggles: true,
        },
    }
}

/// Whether `event` shows or hides the main window on `system`: a left click,
/// once the button comes up, on Windows only.
#[must_use]
pub fn toggles(system: System, event: &TrayIconEvent) -> bool {
    let is_click = matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    );
    is_click && clicks(system).toggles
}
