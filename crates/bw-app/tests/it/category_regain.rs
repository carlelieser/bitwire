//! A job never keeps a category that is gone (FEATURES F-3.3): it is
//! handed back to the rules, and only a change that drops a category
//! looks for such jobs.

use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, folder, idle, within};
use bw_app::{AddJob, Data, Layers};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use serde_json::json;

const UBUNTU: &str = "https://example.com/ubuntu.iso";

fn isos() -> CategorySetting {
    CategorySetting {
        id: "isos".to_owned(),
        name: "ISOs".to_owned(),
        extensions: vec!["iso".to_owned()],
        folder: None,
    }
}

fn user(categories: Vec<CategorySetting>) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    }
}

fn ubuntu() -> AddJob {
    AddJob {
        input: Locator::parse(UBUNTU).expect("URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_that_drops_no_category_reads_no_jobs() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.add(ubuntu()).await.expect("add");
    let limit = SettingsPatch {
        download_limit: Some(Some("5MB".to_owned())),
        ..SettingsPatch::default()
    };
    idle().await;
    let before = fixture.state.job_list_reads();

    fixture.engine.patch_settings(&limit).await.expect("patch");
    fixture
        .engine
        .patch_settings(&user(vec![isos()]))
        .await
        .expect("patch");

    assert_eq!(fixture.state.job_list_reads(), before);
}

/// An engine on `state` under `layers`.
async fn start(state: &Arc<MemoryState>, layers: Layers) -> Fixture {
    let setup = Setup {
        state: Arc::clone(state),
        layers,
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await
}

/// A job in the person's `isos` category, added by an engine that the
/// flag gives it, and stopped.
async fn sorted_into_isos(state: &Arc<MemoryState>) -> JobId {
    let flag = ("categories.user".to_owned(), json!([isos()]).to_string());
    let layers = Layers {
        flags: vec![flag],
        ..Layers::default()
    };
    let first = start(state, layers).await;
    let job = first.engine.add(ubuntu()).await.expect("add");
    assert_eq!(job.category, "isos");
    first.engine.stop().await;
    job.id
}

#[tokio::test(start_paused = true)]
async fn a_category_gone_with_its_flag_hands_its_jobs_back_at_start() {
    let state = Arc::new(MemoryState::default());
    let id = sorted_into_isos(&state).await;

    let second = start(&state, Layers::default()).await;

    let job = second.engine.job(id).await.expect("job");
    assert_eq!(job.category, "disk_images");
    let counts = second.engine.job_counts().await.expect("counts");
    assert_eq!(
        counts.categories.into_iter().collect::<Vec<_>>(),
        [("disk_images".to_owned(), 1)]
    );
}

#[tokio::test(start_paused = true)]
async fn a_stored_category_the_policy_overrides_hands_its_jobs_back_at_start() {
    let state = Arc::new(MemoryState::default());
    let first = start(&state, Layers::default()).await;
    first
        .engine
        .patch_settings(&user(vec![isos()]))
        .await
        .expect("patch");
    let id = first.engine.add(ubuntu()).await.expect("add").id;
    first.engine.stop().await;
    drop(first);
    let serde_json::Value::Object(values) = json!({ "categories.user": [] }) else {
        unreachable!("an object");
    };
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values,
        ..ManagedPolicy::default()
    };

    let layers = Layers {
        policy: Some(policy),
        ..Layers::default()
    };
    let second = start(&state, layers).await;

    let job = second.engine.job(id).await.expect("job");
    assert_eq!(job.category, "disk_images");
}

#[tokio::test(start_paused = true)]
async fn a_job_undo_puts_back_after_its_category_went_takes_one_from_the_rules() {
    let protocol = GatedProtocol::gated_at(BLOCK);
    // The probe keeps the name, so the rules see an image whenever it runs.
    protocol.suggest(UBUNTU, "ubuntu.iso");
    let fixture = Fixture::start(protocol).await;
    let engine = &fixture.engine;
    engine.patch_settings(&user(vec![isos()])).await.expect("patch");
    let id = engine.add(ubuntu()).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    let removed = engine.remove(id, Data::Keep).await.expect("remove");
    let removal = removed.expect("the removal can be undone");
    engine.patch_settings(&user(Vec::new())).await.expect("patch");

    let restored = engine.restore(removal).await.expect("restore");

    assert_eq!(restored.jobs[0].category, "disk_images");
    assert_eq!(engine.job(id).await.expect("job").category, "disk_images");
}

#[tokio::test(start_paused = true)]
async fn a_category_removed_while_a_job_is_added_is_not_stored_on_it() {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_exists_rendezvous(folder().join("ubuntu.iso"));
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;
    let engine = &fixture.engine;
    engine.patch_settings(&user(vec![isos()])).await.expect("patch");

    // The add reads the settings, then waits at the held name check; the
    // patch runs once it is there, and the check goes on after the patch.
    let none = user(Vec::new());
    let patching = async {
        fixture.storage.rendezvous_held().await;
        let patched = engine.patch_settings(&none).await;
        fixture.storage.release_rendezvous();
        patched
    };
    let both = async { tokio::join!(engine.add(ubuntu()), patching) };
    let (added, patched) = within(both).await.expect("the add and the patch end");

    patched.expect("patch");
    let added = added.expect("add");
    assert_eq!(fixture.storage.rendezvous_arrivals(), 1);
    assert_eq!(added.category, "disk_images");
    assert_eq!(engine.job(added.id).await.expect("job").category, "disk_images");
}
