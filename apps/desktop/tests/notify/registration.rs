use bitwire_desktop::notify::registration::{
    ACTIVATED_ARGUMENT, App, ICON_FILE, Identity, Reach, Value, app_key, class_key, identity, reach_of,
    removed, values,
};
use bitwire_desktop::notify::toast::{Sweep, sweep_of};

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
    let app_path = format!(r"Software\Classes\AppUserModelId\{}", identity.app_id);
    let server_path = format!(r"Software\Classes\CLSID\{}\LocalServer32", identity.activator);
    assert_eq!(app_key(&identity), app_path);
    assert_eq!(format!(r"{}\LocalServer32", class_key(&identity)), server_path);
    let value = |key: &str, name, data: &str| Value {
        key: key.to_owned(),
        name,
        data: data.into(),
    };

    assert_eq!(
        values(&identity, &app(), Reach::ActionCenter),
        [
            value(&app_path, "DisplayName", "Bitwire"),
            value(
                &app_path,
                "IconUri",
                r"C:\Users\a\AppData\Local\bitwire\notification.png"
            ),
            value(&app_path, "CustomActivator", identity.activator),
            value(
                &server_path,
                "",
                &format!(r#""C:\Program Files\Bitwire\bitwire-desktop.exe" {ACTIVATED_ARGUMENT}"#)
            ),
        ]
    );
}

#[test]
fn an_elevated_bitwire_names_no_activator_and_takes_away_one_named_before() {
    let identity = identity(IDENTIFIER, false);

    let written = values(&identity, &app(), reach_of(true));

    let names: Vec<&str> = written.iter().map(|value| value.name).collect();
    assert_eq!(names, ["DisplayName", "IconUri"]);
    assert!(written.iter().all(|value| value.key == app_key(&identity)));
    assert_eq!(
        removed(&identity, reach_of(true)),
        [(app_key(&identity), "CustomActivator")]
    );
}

#[test]
fn an_unelevated_bitwire_is_answered_from_the_action_center_and_removes_nothing() {
    let identity = identity(IDENTIFIER, false);

    assert_eq!(reach_of(false), Reach::ActionCenter);
    assert_eq!(values(&identity, &app(), reach_of(false)).len(), 4);
    assert_eq!(removed(&identity, reach_of(false)), []);
}

#[test]
fn without_an_activator_no_toast_outlives_the_run_so_all_leave_the_action_center() {
    assert_eq!(sweep_of(Reach::ActionCenter), Sweep::RunGroup);
    assert_eq!(sweep_of(Reach::ScreenOnly), Sweep::Everything);
}

fn read(path: &str) -> String {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// What the shell registers at each start, named as the installers remove it.
fn registered() -> (String, [String; 2]) {
    let config: serde_json::Value = serde_json::from_str(&read("tauri.conf.json")).expect("the app's config");
    let identifier = config["identifier"].as_str().expect("an identifier").to_owned();
    let identity = identity(&identifier, false);
    (identifier, [app_key(&identity), class_key(&identity)])
}

fn windows_bundle(setting: &str) -> serde_json::Value {
    let config: serde_json::Value = serde_json::from_str(&read("tauri.conf.json")).expect("the app's config");
    config["bundle"]["windows"][setting].clone()
}

#[test]
fn the_nsis_uninstaller_removes_what_the_shell_registers() {
    let (identifier, keys) = registered();
    let hooks = read(
        windows_bundle("nsis")["installerHooks"]
            .as_str()
            .expect("NSIS hooks"),
    );

    let after_uninstall = hooks
        .split("!macro NSIS_HOOK_POSTUNINSTALL")
        .nth(1)
        .and_then(|rest| rest.split("!macroend").next())
        .expect("a post-uninstall hook");

    let commands: Vec<&str> = after_uninstall.lines().map(str::trim).collect();
    for key in keys {
        let removal = format!(r#"DeleteRegKey HKCU "{key}""#);
        assert!(commands.contains(&removal.as_str()), "{removal}");
    }
    let icon = format!(r#"Delete "$LOCALAPPDATA\{identifier}\{ICON_FILE}""#);
    assert!(commands.contains(&icon.as_str()), "{icon}");
}

#[test]
fn the_msi_removes_what_the_shell_registers() {
    let (identifier, keys) = registered();
    let wix = windows_bundle("wix");
    let fragment = read(wix["fragmentPaths"][0].as_str().expect("a WiX fragment"));
    let component = wix["componentRefs"][0].as_str().expect("a component");

    assert!(
        fragment.contains(&format!(r#"<Component Id="{component}""#)),
        "{component}"
    );
    for key in keys {
        let removal = format!(r#"<RemoveRegistryKey Root="HKCU" Key="{key}" Action="removeOnUninstall" />"#);
        assert!(fragment.contains(&removal), "{removal}");
    }
    assert!(fragment.contains(&format!(
        r#"<Directory Id="BitwireLocalData" Name="{identifier}" />"#
    )));
    assert!(fragment.contains(&format!(
        r#"<RemoveFile Id="NotificationIcon" Name="{ICON_FILE}" On="uninstall" />"#
    )));
}

/// A Windows path may hold UTF-16 that is not Unicode; the registry gets it as it is.
#[cfg(windows)]
#[test]
fn a_path_that_is_not_unicode_is_registered_as_the_system_gave_it() {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let unpaired = [
        u16::from(b'C'),
        u16::from(b':'),
        u16::from(b'\\'),
        0xD800,
        u16::from(b'x'),
    ];
    let executable = OsString::from_wide(&unpaired);
    let app = App {
        executable: executable.clone(),
        icon: executable.clone(),
        ..app()
    };

    let registered = values(&identity(IDENTIFIER, false), &app, Reach::ActionCenter);

    let quoted: Vec<u16> = registered[3].data.encode_wide().collect();
    assert_eq!(registered[1].data, executable);
    assert_eq!(&quoted[1..6], &unpaired);
}
