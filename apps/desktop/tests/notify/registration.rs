use bitwire_desktop::notify::registration::{ACTIVATED_ARGUMENT, App, Identity, Value, identity, values};

const IDENTIFIER: &str = "io.github.carlelieser.bitwire";

fn app() -> App {
    App {
        display_name: "Bitwire".to_owned(),
        icon: r"C:\Users\a\AppData\Local\bitwire\notification.png".to_owned(),
        executable: r"C:\Program Files\Bitwire\bitwire-desktop.exe".to_owned(),
    }
}

#[test]
fn toasts_show_under_an_id_of_their_own_apart_from_the_installers_shortcut() {
    let release = identity(IDENTIFIER, false);
    let debug = identity(IDENTIFIER, true);

    assert_ne!(release.app_id, IDENTIFIER);
    assert!(release.app_id.starts_with(IDENTIFIER));
    assert_ne!(release.app_id, debug.app_id);
    assert_ne!(release.activator, debug.activator);
}

#[test]
fn the_activator_is_a_braced_class_id() {
    for build in [false, true] {
        let Identity { activator, .. } = identity(IDENTIFIER, build);
        let inner = activator
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'));
        assert_eq!(inner.map(str::len), Some(36), "{activator}");
    }
}

#[test]
fn the_app_id_names_the_activator_and_the_activator_starts_this_executable() {
    let identity = identity(IDENTIFIER, false);
    let app_key = format!(r"Software\Classes\AppUserModelId\{}", identity.app_id);
    let server_key = format!(r"Software\Classes\CLSID\{}\LocalServer32", identity.activator);
    let value = |key: &str, name, data: &str| Value {
        key: key.to_owned(),
        name,
        data: data.to_owned(),
    };

    assert_eq!(
        values(&identity, &app()),
        [
            value(&app_key, "DisplayName", "Bitwire"),
            value(&app_key, "IconUri", &app().icon),
            value(&app_key, "CustomActivator", identity.activator),
            value(
                &server_key,
                "",
                &format!(r#""{}" {ACTIVATED_ARGUMENT}"#, app().executable)
            ),
        ]
    );
}
