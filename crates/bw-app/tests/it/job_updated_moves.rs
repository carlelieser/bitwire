//! `job.updated` says whether the change put the job in another queue or
//! category (ARCHITECTURE §9.4), so a client reads the sidebar's counts
//! again only then.

mod support;

use bw_app::{AddJob, Data, JobChange, NewQueue, Placement};
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::DomainEvent;
use support::{BLOCK, Fixture, GatedProtocol, URL, idle};

const UBUNTU: &str = "https://example.com/ubuntu.iso";

async fn start() -> Fixture {
    Fixture::start(GatedProtocol::gated_at(BLOCK)).await
}

async fn add(fixture: &Fixture, link: &str, queue: Option<QueueId>) -> JobId {
    let add = AddJob {
        input: Locator::parse(link).expect("URL"),
        directory: None,
        queue,
    };
    fixture.engine.add(add).await.expect("add").id
}

async fn queue(fixture: &Fixture) -> QueueId {
    let new = NewQueue {
        name: "Other".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    fixture.engine.create_queue(new).await.expect("create").id
}

/// Whether each `job.updated` of `id` so far said the job moved.
fn moves(fixture: &Fixture, id: JobId) -> Vec<bool> {
    let events = fixture.events.events();
    let updates = events.iter().filter_map(|event| match event {
        DomainEvent::JobUpdated { job, has_moved } if *job == id => Some(*has_moved),
        _ => None,
    });
    updates.collect()
}

fn category_change(category: &str) -> JobChange {
    JobChange {
        category: Some(Some(category.to_owned())),
        ..JobChange::default()
    }
}

fn rename(name: &str) -> JobChange {
    JobChange {
        name: Some(name.to_owned()),
        ..JobChange::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_move_to_another_queue_says_moved_and_a_reorder_does_not() {
    let fixture = start().await;
    let other = queue(&fixture).await;
    let id = add(&fixture, URL, None).await;
    let neighbour = add(&fixture, UBUNTU, None).await;

    fixture
        .engine
        .move_jobs(&[id], other, Placement::Bottom)
        .await
        .expect("move");
    fixture
        .engine
        .reorder(&[id], Placement::Top)
        .await
        .expect("reorder");

    assert_eq!(moves(&fixture, id), [true, false]);
    assert_eq!(
        moves(&fixture, neighbour),
        [false, false],
        "a neighbour's number changed"
    );
}

#[tokio::test(start_paused = true)]
async fn a_removed_queue_says_its_jobs_moved() {
    let fixture = start().await;
    let doomed = queue(&fixture).await;
    let id = add(&fixture, URL, Some(doomed)).await;

    fixture.engine.remove_queue(doomed).await.expect("remove");

    assert_eq!(moves(&fixture, id), [true]);
}

#[tokio::test(start_paused = true)]
async fn a_category_set_by_hand_says_moved_only_when_it_changes() {
    let fixture = start().await;
    let id = add(&fixture, UBUNTU, None).await;

    for category in ["video", "video"] {
        let change = category_change(category);
        fixture.engine.update_job(id, change).await.expect("update");
    }

    assert_eq!(moves(&fixture, id), [true, false]);
}

#[tokio::test(start_paused = true)]
async fn a_rename_says_moved_only_when_the_rules_give_another_category() {
    let fixture = start().await;
    let id = add(&fixture, UBUNTU, None).await;

    for name in ["clip.mp4", "film.mp4", "notes.txt"] {
        fixture.engine.update_job(id, rename(name)).await.expect("update");
    }

    assert_eq!(moves(&fixture, id), [true, false, true]);
}

#[tokio::test(start_paused = true)]
async fn a_category_taken_away_says_its_jobs_moved() {
    let fixture = start().await;
    let isos = CategorySetting {
        id: "isos".to_owned(),
        name: "ISOs".to_owned(),
        extensions: vec!["iso".to_owned()],
        folder: None,
    };
    let patch = |categories| SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    };
    fixture
        .engine
        .patch_settings(&patch(vec![isos]))
        .await
        .expect("patch");
    let held = queue(&fixture).await;
    fixture.engine.pause_queue(held).await.expect("pause");
    let id = add(&fixture, UBUNTU, Some(held)).await;

    fixture
        .engine
        .patch_settings(&patch(Vec::new()))
        .await
        .expect("patch");
    idle().await;

    assert_eq!(moves(&fixture, id), [true]);
}

const OCTETS: &str = "application/octet-stream";

async fn probed(name: &str, media_type: &str) -> (Fixture, JobId) {
    let fixture = start().await;
    let link = "https://example.com/get?id=5";
    fixture.protocol.suggest_typed(link, name, media_type);
    let id = add(&fixture, link, None).await;
    let job = fixture.wait_for(id, |job| job.completed_bytes == BLOCK).await;
    assert_eq!(job.state, State::Active);
    (fixture, id)
}

#[tokio::test(start_paused = true)]
async fn a_category_the_probes_media_type_picks_says_moved() {
    let (fixture, id) = probed("get", "video/mp4").await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.category, "video");
    assert_eq!(moves(&fixture, id), [true]);
}

#[tokio::test(start_paused = true)]
async fn a_name_the_probe_suggests_says_moved_when_it_sorts_elsewhere() {
    let (fixture, id) = probed("film.mp4", OCTETS).await;

    assert_eq!(moves(&fixture, id), [true]);
}

#[tokio::test(start_paused = true)]
async fn a_probe_that_leaves_the_category_says_nothing() {
    let (fixture, id) = probed("get", OCTETS).await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.category, "other");
    assert_eq!(moves(&fixture, id), Vec::<bool>::new());
}

fn added(fixture: &Fixture, id: JobId) -> usize {
    let events = fixture.events.events();
    let is_added = |event: &&DomainEvent| matches!(event, DomainEvent::JobAdded { job, .. } if *job == id);
    events.iter().filter(is_added).count()
}

#[tokio::test(start_paused = true)]
async fn a_queue_set_by_an_edit_says_moved() {
    let fixture = start().await;
    let other = queue(&fixture).await;
    let id = add(&fixture, UBUNTU, None).await;
    let change = JobChange {
        queue: Some(other),
        ..JobChange::default()
    };

    fixture.engine.update_job(id, change).await.expect("update");

    assert_eq!(moves(&fixture, id), [true]);
}

#[tokio::test(start_paused = true)]
async fn a_job_undo_brings_back_is_announced_as_added() {
    let fixture = start().await;
    let held = queue(&fixture).await;
    fixture.engine.pause_queue(held).await.expect("pause");
    let id = add(&fixture, UBUNTU, Some(held)).await;
    let removed = fixture.engine.remove(id, Data::Keep).await.expect("remove");
    let removal = fixture
        .engine
        .keep_for_undo(vec![removed.expect("undoable")])
        .expect("kept");
    assert_eq!(added(&fixture, id), 1);

    fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(added(&fixture, id), 2);
    assert_eq!(moves(&fixture, id), Vec::<bool>::new());
}
