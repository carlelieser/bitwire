use std::path::PathBuf;

use bw_integrate::browser::{
    BROWSERS, BrowserError, FileRegistration, HostConfig, Outcome, Places, Platform, RegistryRegistration,
    Repair, manifest_path, manifest_text,
};

use crate::support::{MemoryHostRegistry, MemoryManifestFiles};

const PROGRAM: &str = "/opt/bitwire/bitwire-nmhost";

fn config() -> HostConfig {
    HostConfig::standard(PathBuf::from(PROGRAM))
}

fn linux_places() -> Places {
    Places {
        home: Some(PathBuf::from("/home/a")),
        ..Places::default()
    }
}

fn chrome() -> bw_integrate::browser::Browser {
    BROWSERS[0]
}

fn file_registration(files: &MemoryManifestFiles) -> FileRegistration<MemoryManifestFiles> {
    FileRegistration::new(files.clone(), Platform::Linux, linux_places(), config())
}

fn manifest_file() -> PathBuf {
    manifest_path(&chrome(), Platform::Linux, &linux_places()).expect("a manifest path")
}

fn present(_: &std::path::Path) -> std::io::Result<bool> {
    Ok(true)
}

fn absent(_: &std::path::Path) -> std::io::Result<bool> {
    Ok(false)
}

#[test]
fn a_missing_manifest_is_written_and_reported_repaired() {
    let files = MemoryManifestFiles::default();

    let outcome = file_registration(&files).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Missing)));
    assert_eq!(
        files.get(&manifest_file()),
        manifest_text(&config(), &chrome()).ok()
    );
}

#[test]
fn a_current_manifest_is_left_alone() {
    let files = MemoryManifestFiles::default();
    files.put(
        &manifest_file(),
        &manifest_text(&config(), &chrome()).expect("a manifest"),
    );

    let outcome = file_registration(&files).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Connected));
    assert_eq!(files.writes(), 0);
}

#[test]
fn a_manifest_pointing_at_another_program_is_rewritten() {
    let files = MemoryManifestFiles::default();
    let stale = manifest_text(
        &HostConfig::standard(PathBuf::from("/old/bitwire-nmhost")),
        &chrome(),
    )
    .expect("a manifest");
    files.put(&manifest_file(), &stale);

    let outcome = file_registration(&files).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Stale)));
    assert_eq!(
        files.get(&manifest_file()),
        manifest_text(&config(), &chrome()).ok()
    );
}

#[test]
fn a_current_manifest_whose_program_is_gone_is_rewritten() {
    let files = MemoryManifestFiles::default();
    files.put(
        &manifest_file(),
        &manifest_text(&config(), &chrome()).expect("a manifest"),
    );

    let outcome = file_registration(&files).ensure(&chrome(), &absent);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Stale)));
}

#[test]
fn an_unparseable_manifest_is_rewritten() {
    let files = MemoryManifestFiles::default();
    files.put(&manifest_file(), "{not json");

    let outcome = file_registration(&files).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Invalid)));
}

#[test]
fn a_failing_disk_is_never_read_as_connected() {
    let files = MemoryManifestFiles::failing();

    assert_eq!(
        file_registration(&files).ensure(&chrome(), &present),
        Err(BrowserError::Failed {
            operation: bw_integrate::browser::Operation::Read,
            reason: "the disk is read-only".to_owned(),
        })
    );
}

fn windows_places() -> Places {
    Places {
        manifest_folder: Some(PathBuf::from(r"C:\Users\a\Bitwire")),
        ..Places::default()
    }
}

fn registry_registration(
    files: &MemoryManifestFiles,
    registry: &MemoryHostRegistry,
) -> RegistryRegistration<MemoryManifestFiles, MemoryHostRegistry> {
    RegistryRegistration::new(files.clone(), registry.clone(), windows_places(), config())
}

fn windows_manifest() -> PathBuf {
    manifest_path(&chrome(), Platform::Windows, &windows_places()).expect("a manifest path")
}

#[test]
fn windows_writes_the_manifest_and_names_it_in_the_registry() {
    let files = MemoryManifestFiles::default();
    let registry = MemoryHostRegistry::default();

    let outcome = registry_registration(&files, &registry).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Missing)));
    assert_eq!(
        files.get(&windows_manifest()),
        manifest_text(&config(), &chrome()).ok()
    );
    assert_eq!(
        registry.get(r"Software\Google\Chrome\NativeMessagingHosts", "bitwire.nmhost"),
        Some(windows_manifest().as_os_str().to_owned())
    );
}

#[test]
fn windows_leaves_a_manifest_the_registry_already_names() {
    let files = MemoryManifestFiles::default();
    let registry = MemoryHostRegistry::default();
    files.put(
        &windows_manifest(),
        &manifest_text(&config(), &chrome()).expect("a manifest"),
    );
    registry.put(
        r"Software\Google\Chrome\NativeMessagingHosts",
        "bitwire.nmhost",
        windows_manifest().as_os_str(),
    );

    let outcome = registry_registration(&files, &registry).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Connected));
    assert_eq!(files.writes(), 0);
}

#[test]
fn a_registry_pointing_elsewhere_is_repaired() {
    let files = MemoryManifestFiles::default();
    let registry = MemoryHostRegistry::default();
    files.put(
        &windows_manifest(),
        &manifest_text(&config(), &chrome()).expect("a manifest"),
    );
    registry.put(
        r"Software\Google\Chrome\NativeMessagingHosts",
        "bitwire.nmhost",
        r"C:\old\bitwire.nmhost",
    );

    let outcome = registry_registration(&files, &registry).ensure(&chrome(), &present);

    assert_eq!(outcome, Ok(Outcome::Repaired(Repair::Stale)));
    assert_eq!(
        registry.get(r"Software\Google\Chrome\NativeMessagingHosts", "bitwire.nmhost"),
        Some(windows_manifest().as_os_str().to_owned())
    );
}

#[test]
fn without_a_manifest_folder_there_is_no_windows_registration() {
    let files = MemoryManifestFiles::default();
    let registry = MemoryHostRegistry::default();
    let registration =
        RegistryRegistration::new(files.clone(), registry.clone(), Places::default(), config());

    assert_eq!(
        registration.ensure(&chrome(), &present),
        Err(BrowserError::Unavailable)
    );
    assert_eq!(files.writes(), 0);
}
