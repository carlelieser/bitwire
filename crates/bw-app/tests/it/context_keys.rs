//! The keys request contexts are sealed under (ARCHITECTURE §5): a key the
//! keychain does not return is replaced by a new one under a fresh id,
//! never by one under the old name, so every row keeps opening with the key
//! it names, and a row whose key is gone fails alone. A key the keychain
//! holds but cannot hand back is unreadable, and a database that fails
//! while the key is looked up is the engine's failure, not the keychain's.

mod support;

use std::sync::Arc;

use bw_app::{AddJob, AppError, Data, NewJob, Removed};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, JobRecord, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use bw_testkit::fakes::{MemoryCredentials, MemoryState};
use support::faulty_state::FaultyState;
use support::{Fixture, GatedProtocol, Setup, URL};

fn with_cookies() -> NewJob {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new("session=abc")),
            ..RequestContext::default()
        },
        ..job.into()
    }
}

/// An engine on `state` and `credentials` with its default queue paused.
async fn paused_on(state: Arc<MemoryState>, credentials: Arc<MemoryCredentials>) -> Fixture {
    let setup = Setup {
        state,
        credentials,
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    fixture
}

/// An engine on `fixture`'s state and keychain, as after a restart: it has
/// read no key yet.
async fn restarted(fixture: Fixture) -> Fixture {
    fixture.engine.stop().await;
    paused_on(fixture.state.clone(), fixture.credentials.clone()).await
}

async fn add(fixture: &Fixture) -> JobId {
    fixture.engine.add(with_cookies()).await.expect("add").id
}

/// Resumes the queue and waits for each job to run.
async fn all_run(fixture: &Fixture, ids: &[JobId]) {
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
    for id in ids {
        let ended = |job: &JobRecord| matches!(job.state, State::Active | State::Failed(_));
        let job = fixture.wait_for(*id, ended).await;
        assert_eq!(job.state, State::Active, "{job:?}");
    }
}

/// Hides every key from the keychain, as one that wrongly reports none
/// does, and gives back a call that shows them again.
fn hide_keys(credentials: &MemoryCredentials) -> impl FnOnce() + '_ {
    let keys: Vec<(String, Secret)> = credentials
        .names()
        .into_iter()
        .map(|name| (name.clone(), credentials.secret(&name).expect("a key")))
        .collect();
    credentials.clear();
    move || {
        for (name, key) in keys {
            credentials.put(&name, key.expose());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn undo_after_a_new_key_was_made_brings_back_a_row_that_opens() {
    let fixture = paused_on(Arc::default(), Arc::default()).await;
    let removed_id = add(&fixture).await;
    let fixture = restarted(fixture).await;
    let removed: Removed = fixture
        .engine
        .remove(removed_id, Data::Keep)
        .await
        .expect("remove")
        .expect("held for undo");
    let removal = fixture.engine.keep_for_undo(vec![removed]).expect("kept");

    let show_keys = hide_keys(&fixture.credentials);
    let added = add(&fixture).await;
    show_keys();
    fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(
        fixture.credentials.names().len(),
        2,
        "a second key, under its own name"
    );
    all_run(&fixture, &[removed_id, added]).await;
}

#[tokio::test(start_paused = true)]
async fn a_copied_data_folder_without_rows_never_replaces_the_original_key() {
    let credentials = Arc::new(MemoryCredentials::default());
    let original = paused_on(Arc::default(), credentials.clone()).await;
    let kept = add(&original).await;
    let copy_state = Arc::new(MemoryState::default());
    let key_id = original.state.setting("contexts.key_id").await.expect("read");
    let write = StateWrite::PutSetting {
        key: "contexts.key_id".to_owned(),
        value: key_id.expect("a key id"),
    };
    copy_state.commit(vec![write]).await.expect("commit");

    let copy = paused_on(copy_state, credentials.clone()).await;
    let show_keys = hide_keys(&credentials);
    let copied = add(&copy).await;
    show_keys();

    assert_eq!(credentials.names().len(), 2, "{:?}", credentials.names());
    all_run(&restarted(copy).await, &[copied]).await;
    all_run(&restarted(original).await, &[kept]).await;
}

#[tokio::test(start_paused = true)]
async fn a_lost_key_fails_only_the_rows_it_sealed() {
    let fixture = paused_on(Arc::default(), Arc::default()).await;
    let lost = add(&fixture).await;
    let fixture = restarted(fixture).await;
    fixture.credentials.clear();

    let added = add(&fixture).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");

    let failed = fixture
        .wait_for(lost, |job| matches!(job.state, State::Failed(_)))
        .await;
    let is_storage = matches!(
        failed.state,
        State::Failed(Failure {
            kind: JobErrorKind::Storage,
            ..
        })
    );
    assert!(is_storage, "{failed:?}");
    assert_eq!(failed.error_detail, Some(FailureDetail::CredentialsUnreadable));
    fixture.wait_for_state(added, State::Active).await;
    assert_eq!(fixture.credentials.names().len(), 1, "opening made no key");
}

#[tokio::test(start_paused = true)]
async fn a_key_the_keychain_cannot_hand_back_fails_the_job_as_unreadable() {
    let fixture = paused_on(Arc::default(), Arc::default()).await;
    let id = add(&fixture).await;
    let fixture = restarted(fixture).await;
    fixture.credentials.set_unreadable(true);

    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");

    let failed = fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert_eq!(failed.error_detail, Some(FailureDetail::CredentialsUnreadable));
}

#[tokio::test(start_paused = true)]
async fn a_database_that_fails_while_finding_the_key_is_the_engines_own_failure() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::refusing_setting(state.clone(), "contexts.key_id"));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::held(), port).await;

    let refused = fixture.engine.add(with_cookies()).await;

    assert!(matches!(refused, Err(AppError::State(_))), "{refused:?}");
    assert_eq!(
        fixture.credentials.names(),
        Vec::<String>::new(),
        "no key was made"
    );
}
