//! The uninstallers take the login item away (ARCHITECTURE §10.1): the
//! current user's `Run` value the shell writes, named for the product. An
//! update keeps it. The item's argument is the one a start reads, and the
//! Settings view reads the item afresh each time it is built.

use std::path::Path;
use std::sync::Mutex;

use bitwire_desktop::login_item::{LaunchAtLogin, SystemView, names, refresh_line};
use bw_integrate::login_item::{
    HIDDEN, LoginItemError, LoginItemPort, LoginItemState, Operation, RUN_KEY, Refreshed,
};
use serde_json::{Value, json};

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn config() -> Value {
    serde_json::from_str(&read("tauri.conf.json")).expect("the app's config")
}

fn value_name(config: &Value) -> String {
    config["productName"].as_str().expect("a product name").to_owned()
}

#[test]
fn the_nsis_uninstaller_removes_the_login_item_but_not_in_an_update() {
    let config = config();
    let hooks = read(
        config["bundle"]["windows"]["nsis"]["installerHooks"]
            .as_str()
            .expect("NSIS hooks"),
    );
    let after_uninstall = hooks
        .split("!macro NSIS_HOOK_POSTUNINSTALL")
        .nth(1)
        .and_then(|rest| rest.split("!macroend").next())
        .expect("a post-uninstall hook");
    let lines: Vec<&str> = after_uninstall.lines().map(str::trim).collect();

    let removal = format!(r#"DeleteRegValue HKCU "{RUN_KEY}" "{}""#, value_name(&config));
    let at = lines.iter().position(|line| *line == removal);
    let at = at.unwrap_or_else(|| panic!("{removal} in {after_uninstall}"));
    assert_eq!(lines.get(at.wrapping_sub(1)), Some(&"${If} $UpdateMode <> 1"));
    assert_eq!(lines.get(at + 1), Some(&"${EndIf}"));
}

#[test]
fn the_msi_removes_the_login_item_on_removal_but_not_in_an_upgrade() {
    let config = config();
    let wix = &config["bundle"]["windows"]["wix"];
    let paths = wix["fragmentPaths"].as_array().expect("WiX fragments");
    let fragment = paths
        .iter()
        .filter_map(Value::as_str)
        .map(read)
        .find(|fragment| fragment.contains(r#"Id="RemoveLoginItem""#))
        .expect("a fragment removing the login item");
    let component = r#"<Component Id="LoginItemCleanup""#;
    let refs = wix["componentRefs"].as_array().expect("component refs");

    assert!(refs.contains(&Value::from("LoginItemCleanup")), "{refs:?}");
    assert!(fragment.contains(component), "{fragment}");
    let command = format!(
        r#"Value="&quot;[SystemFolder]reg.exe&quot; delete &quot;HKCU\{RUN_KEY}&quot; /v &quot;{}&quot; /f""#,
        value_name(&config)
    );
    assert!(fragment.contains(&command), "{command}");
    assert!(
        fragment.contains(r#"<Custom Action="RemoveLoginItem" Before="RemoveRegistryValues">REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE</Custom>"#),
        "{fragment}"
    );
}

#[test]
fn a_login_items_start_is_a_hidden_start() {
    let argv = ["/usr/bin/bitwire-desktop".to_owned(), HIDDEN.to_owned()];

    assert!(bitwire_desktop::launch::is_hidden_start(&argv));
}

struct FakeItem(Mutex<Result<LoginItemState, LoginItemError>>);

impl FakeItem {
    fn set_status(&self, status: Result<LoginItemState, LoginItemError>) {
        *self.0.lock().expect("the status") = status;
    }
}

impl LoginItemPort for FakeItem {
    fn status(&self) -> Result<LoginItemState, LoginItemError> {
        self.0.lock().expect("the status").clone()
    }

    fn set(&self, _is_on: bool) -> Result<LoginItemState, LoginItemError> {
        unreachable!("the view only reads")
    }

    fn refresh(&self, _exists: &dyn Fn(&Path) -> std::io::Result<bool>) -> Result<Refreshed, LoginItemError> {
        unreachable!("the view only reads")
    }

    fn open_settings(&self) -> Result<(), LoginItemError> {
        unreachable!("the view only reads")
    }
}

#[test]
fn each_view_reads_the_system_afresh() {
    let item = FakeItem(Mutex::new(Ok(LoginItemState::On)));
    let first = SystemView::read(&item);
    item.set_status(Ok(LoginItemState::NeedsApproval));

    let second = SystemView::read(&item);

    assert_eq!(
        serde_json::to_value(first).ok(),
        Some(json!({ "launchAtLogin": { "state": "on" } }))
    );
    assert_eq!(
        serde_json::to_value(second).ok(),
        Some(json!({ "launchAtLogin": { "state": "needsApproval" } }))
    );
    item.set_status(Err(LoginItemError::Unavailable));
    assert_eq!(
        SystemView::read(&item).launch_at_login,
        LaunchAtLogin::Refused(LoginItemError::Unavailable)
    );
}

#[test]
fn a_starts_refresh_writes_a_line_naming_no_path() {
    let failed = LoginItemError::Failed {
        operation: Operation::Write,
        reason: "/home/a/.config/autostart is read-only".to_owned(),
    };

    assert_eq!(refresh_line(&Ok(Refreshed::Kept)), None);
    assert_eq!(refresh_line(&Err(LoginItemError::Unavailable)), None);
    assert_eq!(
        refresh_line(&Ok(Refreshed::Rewritten)),
        Some("info login_item.refresh outcome=rewritten")
    );
    assert_eq!(
        refresh_line(&Ok(Refreshed::OtherCopy)),
        Some("info login_item.refresh outcome=other_copy")
    );
    assert_eq!(
        refresh_line(&Err(failed)),
        Some("warn login_item.refresh outcome=failed kind=failed")
    );
    assert_eq!(
        refresh_line(&Err(LoginItemError::AppImageUnknown)),
        Some("warn login_item.refresh outcome=failed kind=app_image_unknown")
    );
    assert_eq!(
        refresh_line(&Err(LoginItemError::UnwritablePath)),
        Some("warn login_item.refresh outcome=failed kind=unwritable_path")
    );
    assert_eq!(
        refresh_line(&Err(LoginItemError::KeptOff)),
        Some("warn login_item.refresh outcome=failed kind=kept_off")
    );
}

/// A debug build never takes over the installed app's item.
#[test]
fn this_build_goes_by_its_own_names() {
    let names = names("Bitwire");
    let expected = if cfg!(debug_assertions) {
        ("Bitwire (dev)", "bitwire-dev.desktop")
    } else {
        ("Bitwire", "bitwire.desktop")
    };

    assert_eq!((names.shown.as_str(), names.file.as_str()), expected);
}
