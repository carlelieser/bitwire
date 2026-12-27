use std::path::{Path, PathBuf};

use bw_integrate::browser::{
    BROWSERS, BrowserError, CHROMIUM_ID, FIREFOX_ID, HOST_NAME, HostConfig, Places, Platform, detection_path,
    manifest_path, manifest_text, registry_key,
};

fn places() -> Places {
    Places {
        home: Some(PathBuf::from("/home/a")),
        config_home: None,
        local_app_data: Some(PathBuf::from(r"C:\Users\a\AppData\Local")),
        app_data: Some(PathBuf::from(r"C:\Users\a\AppData\Roaming")),
        manifest_folder: Some(PathBuf::from(r"C:\Users\a\Bitwire")),
    }
}

fn by_name(name: &str) -> bw_integrate::browser::Browser {
    BROWSERS
        .iter()
        .find(|browser| browser.name == name)
        .copied()
        .expect("a browser")
}

fn config() -> HostConfig {
    HostConfig::standard(PathBuf::from("/opt/bitwire/bitwire-nmhost"))
}

#[test]
fn detection_is_the_browsers_user_folder_on_each_system() {
    let places = places();
    let chrome = by_name("Chrome");
    assert_eq!(
        detection_path(&chrome, Platform::Macos, &places),
        Some(PathBuf::from("/home/a/Library/Application Support/Google/Chrome"))
    );
    assert_eq!(
        detection_path(&chrome, Platform::Linux, &places),
        Some(PathBuf::from("/home/a/.config/google-chrome"))
    );
    assert_eq!(
        detection_path(&chrome, Platform::Windows, &places),
        Some(
            PathBuf::from(r"C:\Users\a\AppData\Local")
                .join("Google")
                .join("Chrome")
                .join("User Data")
        )
    );
    let firefox = by_name("Firefox");
    assert_eq!(
        detection_path(&firefox, Platform::Macos, &places),
        Some(PathBuf::from("/home/a/Library/Application Support/Firefox"))
    );
    assert_eq!(
        detection_path(&firefox, Platform::Linux, &places),
        Some(PathBuf::from("/home/a/.mozilla/firefox"))
    );
    assert_eq!(
        detection_path(&firefox, Platform::Windows, &places),
        Some(
            PathBuf::from(r"C:\Users\a\AppData\Roaming")
                .join("Mozilla")
                .join("Firefox")
        )
    );
}

#[test]
fn linux_detection_honors_a_config_home() {
    let mut places = places();
    places.config_home = Some(PathBuf::from("/home/a/cfg"));
    assert_eq!(
        detection_path(&by_name("Edge"), Platform::Linux, &places),
        Some(PathBuf::from("/home/a/cfg/microsoft-edge"))
    );
    places.config_home = Some(PathBuf::from("cfg"));
    assert_eq!(
        detection_path(&by_name("Edge"), Platform::Linux, &places),
        Some(PathBuf::from("/home/a/.config/microsoft-edge"))
    );
}

#[test]
fn detection_is_unknown_without_its_base_folder() {
    let places = Places::default();
    for platform in [Platform::Macos, Platform::Linux, Platform::Windows] {
        assert_eq!(detection_path(&by_name("Chrome"), platform, &places), None);
    }
}

#[test]
fn the_manifest_lives_in_the_hosts_folder_except_on_windows() {
    let places = places();
    assert_eq!(
        manifest_path(&by_name("Chrome"), Platform::Macos, &places),
        Some(PathBuf::from(
            "/home/a/Library/Application Support/Google/Chrome/NativeMessagingHosts/bitwire.nmhost"
        ))
    );
    assert_eq!(
        manifest_path(&by_name("Firefox"), Platform::Macos, &places),
        Some(PathBuf::from(
            "/home/a/Library/Application Support/Mozilla/NativeMessagingHosts/bitwire.nmhost"
        ))
    );
    assert_eq!(
        manifest_path(&by_name("Chrome"), Platform::Linux, &places),
        Some(PathBuf::from(
            "/home/a/.config/google-chrome/NativeMessagingHosts/bitwire.nmhost"
        ))
    );
    assert_eq!(
        manifest_path(&by_name("Firefox"), Platform::Linux, &places),
        Some(PathBuf::from(
            "/home/a/.mozilla/native-messaging-hosts/bitwire.nmhost"
        ))
    );
    assert_eq!(
        manifest_path(&by_name("Chrome"), Platform::Windows, &places),
        Some(
            PathBuf::from(r"C:\Users\a\Bitwire")
                .join("native-hosts")
                .join("chrome")
                .join("bitwire.nmhost")
        )
    );
}

#[test]
fn the_windows_registry_key_names_the_vendor() {
    assert_eq!(
        registry_key(&by_name("Chrome")),
        r"Software\Google\Chrome\NativeMessagingHosts"
    );
    assert_eq!(
        registry_key(&by_name("Brave")),
        r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts"
    );
    assert_eq!(
        registry_key(&by_name("Firefox")),
        r"Software\Mozilla\NativeMessagingHosts"
    );
}

#[test]
fn the_manifest_names_the_host_and_its_allowed_origins() {
    let chrome = serde_json::from_str::<serde_json::Value>(
        &manifest_text(&config(), &by_name("Chrome")).expect("a manifest"),
    )
    .expect("JSON");
    assert_eq!(chrome["name"].as_str(), Some(HOST_NAME));
    assert_eq!(chrome["path"].as_str(), Some("/opt/bitwire/bitwire-nmhost"));
    assert_eq!(chrome["type"].as_str(), Some("stdio"));
    assert_eq!(
        chrome["allowed_origins"],
        serde_json::json!([format!("chrome-extension://{CHROMIUM_ID}/")])
    );

    let firefox = serde_json::from_str::<serde_json::Value>(
        &manifest_text(&config(), &by_name("Firefox")).expect("a manifest"),
    )
    .expect("JSON");
    assert_eq!(
        firefox["allowed_origins"],
        serde_json::json!([format!("moz-extension://{FIREFOX_ID}")])
    );
}

#[test]
fn a_relative_host_program_is_refused() {
    let relative = HostConfig::standard(PathBuf::from("bitwire-nmhost"));
    assert_eq!(
        manifest_text(&relative, &by_name("Chrome")),
        Err(BrowserError::UnwritablePath)
    );
    assert!(Path::new("x").is_relative());
}
