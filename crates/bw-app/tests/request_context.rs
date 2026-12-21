//! A job's request context through the engine: stored sealed only when it
//! has something in it, refused before anything is stored, never added
//! without the keychain, and brought back by Undo with its job.

mod support;

use bw_app::{AddJob, AppError, Data, NewJob};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::RequestField;
use support::{Fixture, GatedProtocol, URL};

const KEY: &str = "request-context-key";

fn job() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

fn with_cookies(cookies: &str) -> NewJob {
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new(cookies)),
            ..RequestContext::default()
        },
        ..job().into()
    }
}

async fn stored(fixture: &Fixture, id: JobId) -> Option<bw_core::ports::SealedContext> {
    fixture.state.request_context(id).await.expect("read")
}

#[tokio::test(start_paused = true)]
async fn only_a_job_with_a_context_stores_one_and_needs_the_key() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    let plain = fixture.engine.add(job()).await.expect("add").id;
    assert_eq!(stored(&fixture, plain).await, None);
    assert_eq!(fixture.credentials.secret(KEY), None, "no key was made for it");

    let private = fixture
        .engine
        .add(with_cookies("session=abc"))
        .await
        .expect("add")
        .id;
    let sealed = stored(&fixture, private).await.expect("sealed");
    assert_eq!(sealed.nonce.len(), 24, "an XChaCha20 nonce");
    assert!(fixture.credentials.secret(KEY).is_some(), "the key was made");
}

#[tokio::test(start_paused = true)]
async fn without_the_keychain_a_job_with_a_context_is_not_added() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    fixture.credentials.set_unavailable(true);

    let refused = fixture.engine.add(with_cookies("session=hunter2")).await;

    let Err(AppError::Credentials(error)) = refused else {
        panic!("added without the keychain: {refused:?}");
    };
    assert!(!error.to_string().contains("hunter2"), "{error}");
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    fixture
        .engine
        .add(job())
        .await
        .expect("a job without a context needs no keychain");
}

#[tokio::test(start_paused = true)]
async fn a_refused_option_adds_nothing_and_makes_no_key() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    let refused = fixture.engine.add(with_cookies("session=hunter2\r\n")).await;

    let Err(AppError::RequestOption(refusal)) = refused else {
        panic!("added: {refused:?}");
    };
    assert_eq!(refusal.field, RequestField::Cookies);
    assert!(!refusal.reason.contains("hunter2"), "{}", refusal.reason);
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    assert_eq!(fixture.credentials.secret(KEY), None);
}

#[tokio::test(start_paused = true)]
async fn undo_brings_the_context_back_with_its_job() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = fixture
        .engine
        .add(with_cookies("session=abc"))
        .await
        .expect("add")
        .id;
    fixture.wait_for_state(id, State::Active).await;
    let before = stored(&fixture, id).await.expect("sealed");

    let removed = fixture.engine.remove(id, Data::Keep).await.expect("remove");
    assert_eq!(stored(&fixture, id).await, None, "the context left with its job");
    let removal = fixture
        .engine
        .keep_for_undo(removed.into_iter().collect())
        .expect("kept for undo");
    fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(stored(&fixture, id).await, Some(before));
}
