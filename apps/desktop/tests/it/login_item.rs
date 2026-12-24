//! The uninstallers take the login item away (ARCHITECTURE §10.1): the
//! current user's `Run` value the shell writes, named for the product. An
//! update keeps it. And the item's argument is the one a start reads.

use bw_integrate::login_item::{HIDDEN, RUN_KEY};
use serde_json::Value;

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{path}")).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn config() -> Value {
    serde_json::from_str(&read("tauri.conf.json")).expect("the app's config")
}

/// The value's name: the product name, as `package_info().name` gives it.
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
