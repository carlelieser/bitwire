use std::time::{Duration, Instant};

use crate::support::{Release, UpdateServer};
use bitwire_desktop::update::progress::Progress;
use bitwire_desktop::update::release::{self, Package, ProxyChoice};
use bitwire_desktop::update::{Check, is_due};
use bw_core::api::settings::UpdateChannel::{self, Beta, Stable};
use bw_private::CheckedFolder;
use tauri::App;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

pub(crate) fn app(updater: serde_json::Value) -> App<MockRuntime> {
    app_at("1.0.0", updater)
}

pub(crate) fn app_at(version: &str, updater: serde_json::Value) -> App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = version.parse().expect("version");
    context.config_mut().plugins.0.insert("updater".into(), updater);
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .expect("app")
}

pub(crate) fn signed(version: &str) -> Release<'_> {
    Release {
        version,
        signed_as: Some(version),
        package: b"the new app",
    }
}

async fn offered(app: &App<MockRuntime>, channel: UpdateChannel) -> Option<String> {
    let update = release::find(app.handle(), channel, ProxyChoice::Direct)
        .await
        .expect("check");
    update.map(|update| update.version)
}

pub(crate) async fn downloaded(app: &App<MockRuntime>) -> Result<Package, String> {
    let update = release::find(app.handle(), Stable, ProxyChoice::Direct)
        .await
        .expect("check");
    release::download(update.expect("an update"), |_| ()).await
}

const BIG_SIZE: usize = 2_000_000;

async fn reports(server: &UpdateServer) -> Vec<Progress> {
    let app = app(server.config());
    let update = release::find(app.handle(), Stable, ProxyChoice::Direct)
        .await
        .expect("check");
    let mut told = Vec::new();
    release::download(update.expect("an update"), |progress| told.push(progress))
        .await
        .expect("download");
    told
}

#[tokio::test]
async fn each_channel_offers_its_own_newer_release() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    server.publish("beta", &signed("1.2.0-beta.1"));
    let app = app(server.config());

    assert_eq!(offered(&app, Stable).await.as_deref(), Some("1.1.0"));
    assert_eq!(offered(&app, Beta).await.as_deref(), Some("1.2.0-beta.1"));
}

#[tokio::test]
async fn the_same_or_an_older_release_is_no_update() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.0.0"));
    server.publish("beta", &signed("1.0.0-beta.9"));
    let app = app(server.config());

    assert_eq!(offered(&app, Stable).await, None);
    assert_eq!(offered(&app, Beta).await, None);
}

#[tokio::test]
async fn a_package_signed_by_another_key_is_refused() {
    let server = UpdateServer::start().await;
    server.publish(
        "stable",
        &Release {
            signed_as: None,
            ..signed("1.1.0")
        },
    );

    let refusal = downloaded(&app(server.config())).await.err().expect("a refusal");

    assert!(refusal.contains("signature doesn't match"), "{refusal}");
}

/// A feed could otherwise pass off an old, rightly signed release as new.
#[tokio::test]
async fn a_package_signed_for_another_version_is_refused() {
    let server = UpdateServer::start().await;
    server.publish(
        "stable",
        &Release {
            signed_as: Some("0.9.0"),
            ..signed("1.1.0")
        },
    );

    let refusal = downloaded(&app(server.config())).await.err().expect("a refusal");

    assert!(refusal.contains("signature doesn't match"), "{refusal}");
}

#[tokio::test]
async fn progress_grows_and_ends_at_the_whole_package() {
    let server = UpdateServer::start().await;
    server.publish(
        "stable",
        &Release {
            package: &vec![7; BIG_SIZE],
            ..signed("1.1.0")
        },
    );

    let told = reports(&server).await;

    let received: Vec<u64> = told.iter().map(|it| it.received).collect();
    assert!(received.len() > 2 && received.len() <= 101, "{}", received.len());
    assert!(received.windows(2).all(|pair| pair[0] < pair[1]), "{received:?}");
    assert_eq!(
        told.last(),
        Some(&Progress {
            received: BIG_SIZE as u64,
            total: Some(BIG_SIZE as u64)
        })
    );
}

#[tokio::test]
async fn a_package_of_unknown_size_reports_no_percentage() {
    let server = UpdateServer::start().await;
    server.publish(
        "stable",
        &Release {
            package: &vec![7; BIG_SIZE],
            ..signed("1.1.0")
        },
    );
    server.hide_size();

    let told = reports(&server).await;

    assert_eq!(told, []);
}

#[tokio::test]
async fn a_kept_package_is_there_after_a_restart_until_it_is_old() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let first = app(server.config());
    let folder = crate::support::data_folder();

    let package = downloaded(&first).await.expect("download");
    package.save(folder.path()).expect("save");

    let next = app(server.config());
    let kept = CheckedFolder::open(folder.path()).expect("a checked data folder");
    let restored = Package::restore(next.handle(), &kept).expect("restore");
    assert_eq!(restored.version(), "1.1.0");
    let updated = app_at("1.1.0", server.config());
    assert!(Package::restore(updated.handle(), &kept).is_err());
}

/// The shell never makes the data folder (ARCHITECTURE §9.1).
#[tokio::test]
async fn a_package_is_not_kept_before_the_data_folder_is_made_and_none_is_made() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let app = app(server.config());
    let folder = crate::support::data_folder();
    let data = folder.path().join("data");
    let package = downloaded(&app).await.expect("download");

    let saved = package.save(&data);

    assert_eq!(
        saved.map_err(|error| error.kind()),
        Err(std::io::ErrorKind::NotFound)
    );
    assert!(!data.exists(), "the shell made the data folder");
}

/// The shell writes only in a data folder it checked itself (#489).
#[cfg(unix)]
#[tokio::test]
async fn a_package_is_not_kept_in_a_data_folder_others_can_write_in() {
    use std::os::unix::fs::PermissionsExt;
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let data = crate::support::data_folder();
    std::fs::set_permissions(data.path(), std::fs::Permissions::from_mode(0o777)).expect("open it");
    let package = downloaded(&app(server.config())).await.expect("download");

    let saved = package.save(data.path());

    assert!(saved.is_err());
    assert_eq!(std::fs::read_dir(data.path()).expect("data folder").count(), 0);
}

#[tokio::test]
async fn a_kept_package_that_changed_on_disk_is_not_used() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    let app = app(server.config());
    let folder = crate::support::data_folder();
    let package = downloaded(&app).await.expect("download");
    package.save(folder.path()).expect("save");

    std::fs::write(folder.path().join("updates/package"), b"something else").expect("tamper");

    let kept = CheckedFolder::open(folder.path()).expect("a checked data folder");
    assert!(Package::restore(app.handle(), &kept).is_err());
}

/// No cookies and nothing that tells one install from another.
#[tokio::test]
async fn a_check_sends_nothing_that_identifies_the_user() {
    let server = UpdateServer::start().await;
    server.publish("stable", &signed("1.1.0"));
    downloaded(&app(server.config())).await.expect("download");

    let requests = server.requests();

    assert_eq!(requests.len(), 2);
    for request in requests {
        let names: Vec<_> = request
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once(':'))
            .map(|(name, _)| name.to_lowercase())
            .filter(|name| !["accept", "host", "user-agent", "accept-encoding"].contains(&name.as_str()))
            .collect();
        assert_eq!(names, [""; 0], "{request}");
    }
}

#[tokio::test]
async fn an_unreachable_feed_is_explained() {
    let server = UpdateServer::start().await;
    let app = app(server.config());

    let refusal = release::find(app.handle(), Stable, ProxyChoice::Direct)
        .await
        .err()
        .expect("a refusal");

    assert_eq!(refusal, "Bitwire can't reach the update server. Try again later.");
}

#[test]
fn a_build_without_a_key_cannot_update() {
    let app = app(serde_json::json!({ "endpoints": [], "pubkey": "" }));

    assert!(!release::is_configured(app.handle()));
}

#[test]
fn checks_daily_sooner_after_a_failure_and_at_once_for_another_channel() {
    const HOUR: Duration = Duration::from_secs(3_600);
    let at = Instant::now();
    let passed = Check {
        at,
        channel: Stable,
        has_failed: false,
    };
    let failed = Check {
        has_failed: true,
        ..passed
    };

    assert!(is_due(None, Stable, at));
    assert!(!is_due(Some(passed), Stable, at + 23 * HOUR));
    assert!(is_due(Some(passed), Stable, at + 24 * HOUR));
    assert!(!is_due(Some(failed), Stable, at + HOUR / 2));
    assert!(is_due(Some(failed), Stable, at + HOUR));
    assert!(is_due(Some(passed), Beta, at));
}

#[test]
fn the_app_reads_its_channel_over_https_and_insists_on_signed_versions() {
    let config = include_str!("../../tauri.conf.json");
    let config: serde_json::Value = serde_json::from_str(config).expect("JSON");
    let updater = &config["plugins"]["updater"];

    let feed = updater["endpoints"][0].as_str().expect("a feed");
    assert!(
        feed.starts_with("https://") && feed.ends_with("/{{channel}}.json"),
        "{feed}"
    );
    assert_eq!(updater["requireSignedVersion"], true);
    assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
}
