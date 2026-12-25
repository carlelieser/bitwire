//! What a click on the icon does on each system (FEATURES §5.1, #567).

use bitwire_desktop::tray::click::{Clicks, System, clicks, toggles};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent, TrayIconId};
use tauri::{PhysicalPosition, Rect};

fn click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
    TrayIconEvent::Click {
        id: TrayIconId::new("bitwire"),
        position: PhysicalPosition::new(0.0, 0.0),
        rect: Rect::default(),
        button,
        button_state,
    }
}

fn double_click() -> TrayIconEvent {
    TrayIconEvent::DoubleClick {
        id: TrayIconId::new("bitwire"),
        position: PhysicalPosition::new(0.0, 0.0),
        rect: Rect::default(),
        button: MouseButton::Left,
    }
}

#[test]
fn opens_the_menu_on_macos_and_linux_and_toggles_on_windows() {
    let menu = Clicks {
        menu_on_left_click: true,
        toggles: false,
    };
    assert_eq!(clicks(System::MacOs), menu);
    assert_eq!(clicks(System::Linux), menu);
    assert_eq!(
        clicks(System::Windows),
        Clicks {
            menu_on_left_click: false,
            toggles: true,
        }
    );
}

#[test]
fn windows_toggles_on_a_left_click_once_the_button_comes_up() {
    assert!(toggles(
        System::Windows,
        &click(MouseButton::Left, MouseButtonState::Up)
    ));
    assert!(!toggles(
        System::Windows,
        &click(MouseButton::Left, MouseButtonState::Down)
    ));
    assert!(!toggles(
        System::Windows,
        &click(MouseButton::Right, MouseButtonState::Up)
    ));
    assert!(!toggles(System::Windows, &double_click()));
}

#[test]
fn linux_and_macos_never_toggle() {
    for system in [System::Linux, System::MacOs] {
        for event in [
            click(MouseButton::Left, MouseButtonState::Up),
            click(MouseButton::Left, MouseButtonState::Down),
            click(MouseButton::Middle, MouseButtonState::Up),
            double_click(),
        ] {
            assert!(!toggles(system, &event), "{system:?} toggled on {event:?}");
        }
    }
}
