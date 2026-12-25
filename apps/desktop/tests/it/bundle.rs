//! The bundle's configuration and the packages' registrations (ARCHITECTURE
//! §10.1): the main window is created hidden, so the shell alone first
//! shows it; the Linux desktop entry asks the launcher for an activation
//! token, which it hands only to an entry with startup notification, and
//! passes the links and files a person opens with Bitwire; the AppImage
//! takes the deb's entry (tauri-bundler 2.13, `linuxdeploy.rs`). Bitwire is
//! offered for a type, never imposed on it (FEATURES F-1.3).

use serde_json::Value;

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn config(name: &str) -> Value {
    let text = std::fs::read_to_string(format!("{DIR}/{name}")).expect(name);
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn the_main_window_is_created_hidden_for_the_shell_to_show() {
    let config = config("tauri.conf.json");
    let windows = config["app"]["windows"].as_array().expect("the windows");
    let main = windows
        .iter()
        .find(|window| window["label"] == "main")
        .expect("the main window");

    assert_eq!(main["visible"], Value::Bool(false), "{main}");
}

/// The Linux packages' desktop entry, the same for the deb and the rpm.
fn linux_entry() -> String {
    let config = config("tauri.conf.json");
    let linux = &config["bundle"]["linux"];
    let template = linux["deb"]["desktopTemplate"]
        .as_str()
        .expect("the deb's template");
    assert_eq!(linux["rpm"]["desktopTemplate"].as_str(), Some(template));
    std::fs::read_to_string(format!("{DIR}/{template}")).expect("the template")
}

#[test]
fn the_linux_packages_entry_asks_the_launcher_for_an_activation_token() {
    let entry = linux_entry();

    let lines: Vec<&str> = entry.lines().collect();
    assert_eq!(lines.first(), Some(&"[Desktop Entry]"));
    assert!(lines.contains(&"StartupNotify=true"), "{entry}");
}

/// The bundler's own `{{exec_arg}}` is empty with no deep-link scheme and no
/// file association for Linux, so the entry gives the field code itself.
#[test]
fn the_linux_packages_entry_passes_the_opened_links_and_files_to_the_app() {
    let entry = linux_entry();

    let execs: Vec<&str> = entry.lines().filter(|line| line.starts_with("Exec=")).collect();
    assert_eq!(execs, ["Exec={{exec}} %U"], "{entry}");
}

/// macOS lists Bitwire for a text file of links without taking `.txt` from
/// the person's editor, and owns no type.
#[test]
fn macos_offers_bitwire_for_text_files_and_owns_no_type() {
    let config = config("tauri.macos.conf.json");
    let associations = config["bundle"]["fileAssociations"]
        .as_array()
        .expect("the file associations");

    let rank_of = |extension: &str| {
        associations
            .iter()
            .find(|association| {
                association["ext"]
                    .as_array()
                    .is_some_and(|all| all.contains(&extension.into()))
            })
            .map(|association| association["rank"].as_str())
    };
    assert_eq!(rank_of("txt"), Some(Some("Alternate")));
    for association in associations {
        assert_ne!(association["rank"].as_str(), Some("Owner"), "{association}");
        assert!(association["rank"].is_string(), "{association}");
    }
}
