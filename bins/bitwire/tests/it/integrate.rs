//! `integrate browser` against a temporary home: a detected browser gets
//! its manifest written, a current one reads connected, and none detected
//! says so on stderr.

use std::path::{Path, PathBuf};
use std::process::Output;

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bitwire"))
}

fn host() -> PathBuf {
    binary().with_file_name("bitwire-nmhost")
}

fn chrome_folder(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support/Google/Chrome")
    }
    #[cfg(target_os = "linux")]
    {
        home.join(".config/google-chrome")
    }
}

fn manifest_file(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support/Google/Chrome/NativeMessagingHosts/bitwire.nmhost")
    }
    #[cfg(target_os = "linux")]
    {
        home.join(".config/google-chrome/NativeMessagingHosts/bitwire.nmhost")
    }
}

fn run(home: &Path, args: &[&str]) -> Output {
    std::process::Command::new(binary())
        .args(args)
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .expect("start bitwire")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("UTF-8")
}

/// The host beside the binary, removed when the guard goes.
struct HostFile;

impl HostFile {
    fn make() -> Self {
        std::fs::write(host(), "").expect("a host file");
        Self
    }
}

impl Drop for HostFile {
    fn drop(&mut self) {
        drop(std::fs::remove_file(host()));
    }
}

#[test]
fn a_missing_manifest_is_written_and_reported_repaired() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(chrome_folder(dir.path())).expect("a Chrome folder");

    let output = run(dir.path(), &["integrate", "browser"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "✗ Chrome  native host missing, repaired\n");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(manifest_file(dir.path())).expect("a manifest"))
            .expect("JSON");
    assert_eq!(manifest["name"], serde_json::json!("bitwire.nmhost"));
    assert_eq!(manifest["path"], serde_json::json!(host().to_string_lossy()));
    assert_eq!(manifest["type"], serde_json::json!("stdio"));
    assert_eq!(
        manifest["allowed_origins"],
        serde_json::json!(["chrome-extension://ddidigbhgbhojngjhfgjbeamahpablfc/"])
    );
}

#[test]
fn a_current_manifest_reads_connected() {
    let _host = HostFile::make();
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(chrome_folder(dir.path())).expect("a Chrome folder");
    let manifest = serde_json::json!({
        "name": "bitwire.nmhost",
        "path": host().to_string_lossy(),
        "type": "stdio",
        "allowed_origins": ["chrome-extension://ddidigbhgbhojngjhfgjbeamahpablfc/"],
    });
    std::fs::create_dir_all(manifest_file(dir.path()).parent().expect("a parent")).expect("a hosts folder");
    std::fs::write(
        manifest_file(dir.path()),
        serde_json::to_string_pretty(&manifest).expect("JSON"),
    )
    .expect("write the manifest");

    let output = run(dir.path(), &["integrate", "browser"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "✓ Chrome  connected\n");
}

#[test]
fn no_browser_detected_says_so_on_stderr() {
    let dir = tempfile::tempdir().expect("temp dir");

    let output = run(dir.path(), &["integrate", "browser"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_eq!(stderr(&output), "No browsers detected.\n");
}

#[test]
fn json_reports_the_repair() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(chrome_folder(dir.path())).expect("a Chrome folder");

    let output = run(dir.path(), &["integrate", "browser", "--json"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let document: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(
        document,
        serde_json::json!([{
            "browser": "Chrome",
            "status": "repaired",
            "reason": "missing"
        }])
    );
}
