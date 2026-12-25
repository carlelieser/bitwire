//! The bundle's configuration (ARCHITECTURE §10.1): the main window is
//! created hidden, so the shell alone first shows it, and the Linux packages'
//! desktop entry asks for startup notification, without which the launcher
//! hands no activation token. The AppImage takes the deb's entry
//! (tauri-bundler 2.13, `linuxdeploy.rs`).

use serde_json::Value;

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn config() -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{DIR}/tauri.conf.json")).expect("tauri.conf.json"))
        .expect("JSON")
}

#[test]
fn the_main_window_is_created_hidden_for_the_shell_to_show() {
    let config = config();
    let windows = config["app"]["windows"].as_array().expect("the windows");
    let main = windows
        .iter()
        .find(|window| window["label"] == "main")
        .expect("the main window");

    assert_eq!(main["visible"], Value::Bool(false), "{main}");
}

#[test]
fn the_linux_packages_entry_asks_the_launcher_for_an_activation_token() {
    let config = config();
    let linux = &config["bundle"]["linux"];
    let template = linux["deb"]["desktopTemplate"]
        .as_str()
        .expect("the deb's template");

    assert_eq!(linux["rpm"]["desktopTemplate"].as_str(), Some(template));
    let entry = std::fs::read_to_string(format!("{DIR}/{template}")).expect("the template");
    let lines: Vec<&str> = entry.lines().collect();
    assert_eq!(lines.first(), Some(&"[Desktop Entry]"));
    assert!(lines.contains(&"StartupNotify=true"), "{entry}");
    assert!(lines.contains(&"Exec={{exec}}{{exec_arg}}"), "{entry}");
}
