use bitwire_desktop::notify::content::Switches;
use bitwire_desktop::shell_settings::ShellSettings;
use serde_json::json;

#[test]
fn the_settings_a_window_sends_carry_the_notification_switches_beside_the_others() {
    let sent = json!({
        "showSpeed": true,
        "alwaysInDock": false,
        "notifyFinished": false,
        "notifyFailed": true,
        "notifyAdded": false,
        "notifyClipboard": true,
    });

    let settings: ShellSettings = serde_json::from_value(sent).expect("the settings a window sends");

    assert_eq!(
        settings,
        ShellSettings {
            show_speed: true,
            always_in_dock: false,
            notifications: Switches {
                notify_finished: false,
                notify_failed: true,
                notify_added: false,
                notify_clipboard: true,
            },
        }
    );
}

#[test]
fn settings_without_a_switch_are_refused_rather_than_read_as_off() {
    let sent = json!({ "showSpeed": true, "alwaysInDock": false, "notifyFinished": true });

    assert!(serde_json::from_value::<ShellSettings>(sent).is_err());
}
