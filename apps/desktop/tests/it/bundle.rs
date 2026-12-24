//! The Linux packages' desktop entry (ARCHITECTURE §10.1): the launcher hands
//! an activation token only to an entry with startup notification. The
//! AppImage takes the deb's entry (tauri-bundler 2.13, `linuxdeploy.rs`).

use serde_json::Value;

const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn the_linux_packages_entry_asks_the_launcher_for_an_activation_token() {
    let config: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{DIR}/tauri.conf.json")).expect("tauri.conf.json"),
    )
    .expect("JSON");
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
