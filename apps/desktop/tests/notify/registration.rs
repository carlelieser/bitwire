use bitwire_desktop::notify::registration::{ACTIVATED_ARGUMENT, App, Identity, Value, identity, values};

const IDENTIFIER: &str = "io.github.carlelieser.bitwire";

fn app() -> App {
    App {
        display_name: "Bitwire".to_owned(),
        icon: r"C:\Users\a\AppData\Local\bitwire\notification.png".into(),
        executable: r"C:\Program Files\Bitwire\bitwire-desktop.exe".into(),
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
        data: data.into(),
    };

    assert_eq!(
        values(&identity, &app()),
        [
            value(&app_key, "DisplayName", "Bitwire"),
            value(&app_key, "IconUri", r"C:\Users\a\AppData\Local\bitwire\notification.png"),
            value(&app_key, "CustomActivator", identity.activator),
            value(
                &server_key,
                "",
                &format!(r#""C:\Program Files\Bitwire\bitwire-desktop.exe" {ACTIVATED_ARGUMENT}"#)
            ),
        ]
    );
}

/// A Windows path may hold UTF-16 that is not Unicode; the registry gets it as it is.
#[cfg(windows)]
#[test]
fn a_path_that_is_not_unicode_is_registered_as_the_system_gave_it() {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let unpaired = [u16::from(b'C'), u16::from(b':'), u16::from(b'\\'), 0xD800, u16::from(b'x')];
    let executable = OsString::from_wide(&unpaired);
    let app = App {
        executable: executable.clone(),
        icon: executable.clone(),
        ..app()
    };

    let registered = values(&identity(IDENTIFIER, false), &app);

    let quoted: Vec<u16> = registered[3].data.encode_wide().collect();
    assert_eq!(registered[1].data, executable);
    assert_eq!(&quoted[1..6], &unpaired);
}
