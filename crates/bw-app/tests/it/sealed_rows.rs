//! A sealed request-context row opens only as it was sealed (ARCHITECTURE
//! §5): for its own job and revision, unaltered, under the well-formed key
//! it names, and in a format this engine knows; a row sealed before a field
//! was added still opens. Rows sealed here by hand follow the layout §5
//! gives.

use crate::support::{Fixture, GatedProtocol, Setup, URL, within};
use bw_app::{AddJob, NewJob};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, JobRecord, SealedContext, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

/// The format version, the key id, and the revision, big-endian.
const HEADER_LEN: usize = 21;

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

/// Adds `count` jobs with contexts to a paused queue.
async fn paused_adds(fixture: &Fixture, count: usize) -> Vec<JobId> {
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(fixture.engine.add(with_cookies()).await.expect("add").id);
    }
    ids
}

async fn row(fixture: &Fixture, id: JobId) -> SealedContext {
    let stored = fixture.state.request_context(id).await.expect("read");
    stored.expect("a row")
}

async fn put_row(fixture: &Fixture, id: JobId, sealed: SealedContext) {
    let write = StateWrite::PutRequestContext { job: id, sealed };
    fixture.state.commit(vec![write]).await.expect("commit");
}

/// Restarts the engine on the same state and keychain and resumes the
/// queue.
async fn restarted(fixture: Fixture) -> Fixture {
    fixture.engine.stop().await;
    let setup = Setup {
        state: fixture.state.clone(),
        credentials: fixture.credentials.clone(),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
    fixture
}

/// Restarts the engine, resumes the queue, and waits for `id` to run or
/// fail.
async fn run_after_restart(fixture: Fixture, id: JobId) -> (Fixture, JobRecord) {
    let fixture = restarted(fixture).await;
    let ended = |job: &JobRecord| matches!(job.state, State::Active | State::Failed(_));
    let job = fixture.wait_for(id, ended).await;
    (fixture, job)
}

fn unreadable(job: &JobRecord) -> bool {
    let is_storage = matches!(
        job.state,
        State::Failed(Failure {
            kind: JobErrorKind::Storage,
            ..
        })
    );
    is_storage && job.failure_detail() == Some(FailureDetail::CredentialsUnreadable)
}

/// The data folder's only key and its id, read from the keychain as a
/// user could.
fn key(fixture: &Fixture) -> (XChaCha20Poly1305, Vec<u8>) {
    let names = fixture.credentials.names();
    let stored = fixture.credentials.secret(&names[0]).expect("the key");
    let bytes = hex::decode(stored.expose()).expect("hex");
    let id = names[0].strip_prefix("request-context-key-").expect("a key name");
    let cipher = XChaCha20Poly1305::new_from_slice(&bytes).expect("32 bytes");
    (cipher, hex::decode(id).expect("a hex id"))
}

/// A context of cookies alone, as a Bitwire that knew no other field wrote it.
const OLDER_PLAIN: &[u8] = br#"{"cookies":"session=abc"}"#;

/// [`OLDER_PLAIN`] sealed for `id` at `revision`, as the engine seals.
fn sealed_by_hand(fixture: &Fixture, id: JobId, revision: u32) -> SealedContext {
    let (cipher, key_id) = key(fixture);
    let mut header = vec![2];
    header.extend(key_id);
    header.extend(revision.to_be_bytes());
    let mut aad = b"bitwire/request-context\0".to_vec();
    aad.extend_from_slice(&header);
    aad.extend_from_slice(id.to_string().as_bytes());
    let nonce = XNonce::from([9; 24]);
    let payload = Payload {
        msg: OLDER_PLAIN,
        aad: &aad,
    };
    let mut ciphertext = header;
    ciphertext.extend(cipher.encrypt(&nonce, payload).expect("seals"));
    SealedContext {
        nonce: nonce.to_vec(),
        ciphertext,
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_copied_onto_another_job_does_not_open_there() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let ids = paused_adds(&fixture, 2).await;
    let (first, second) = (ids[0], ids[1]);

    let copied = row(&fixture, first).await;
    put_row(&fixture, second, copied).await;
    let (fixture, job) = run_after_restart(fixture, second).await;

    assert!(unreadable(&job), "{job:?}");
    let first = fixture.wait_for_state(first, State::Active).await;
    assert_eq!(first.failure_detail(), None, "its own row still opens");
}

#[tokio::test(start_paused = true)]
async fn two_seals_of_one_context_share_no_nonce_or_ciphertext() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let ids = paused_adds(&fixture, 2).await;

    let (first, second) = (row(&fixture, ids[0]).await, row(&fixture, ids[1]).await);

    assert_ne!(first.nonce, second.nonce);
    assert_ne!(first.ciphertext[HEADER_LEN..], second.ciphertext[HEADER_LEN..]);
}

#[tokio::test(start_paused = true)]
async fn an_altered_row_does_not_open() {
    let alterations: [fn(&mut SealedContext); 5] = [
        |sealed| *sealed.ciphertext.last_mut().expect("a tag") ^= 1,
        |sealed| sealed.ciphertext[HEADER_LEN] ^= 1,
        |sealed| sealed.ciphertext[1] ^= 1,
        |sealed| sealed.ciphertext[HEADER_LEN - 1] = 1,
        |sealed| sealed.ciphertext.truncate(3),
    ];
    for alter in alterations {
        let fixture = Fixture::start(GatedProtocol::held()).await;
        let id = paused_adds(&fixture, 1).await[0];
        let mut sealed = row(&fixture, id).await;
        alter(&mut sealed);
        put_row(&fixture, id, sealed).await;

        let (_, job) = run_after_restart(fixture, id).await;

        assert!(unreadable(&job), "{job:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_in_a_newer_format_says_so() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_adds(&fixture, 1).await[0];
    let mut sealed = row(&fixture, id).await;
    sealed.ciphertext[0] = 3;
    put_row(&fixture, id, sealed).await;

    let (_, job) = run_after_restart(fixture, id).await;

    assert!(unreadable(&job), "{job:?}");
    let message = job.failure.expect("a failure").message;
    assert!(message.contains("a newer Bitwire saved it"), "{message}");
}

#[tokio::test(start_paused = true)]
async fn a_malformed_key_fails_the_job_as_unreadable() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_adds(&fixture, 1).await[0];
    let name = fixture.credentials.names().remove(0);
    fixture.credentials.put(&name, "not a key");

    let (fixture, job) = run_after_restart(fixture, id).await;

    assert!(unreadable(&job), "{job:?}");
    assert_eq!(fixture.protocol.opens(), Vec::new(), "nothing was fetched");
}

#[tokio::test(start_paused = true)]
async fn a_row_sealed_before_a_field_was_added_still_opens() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_adds(&fixture, 1).await[0];
    let older = sealed_by_hand(&fixture, id, 0);
    put_row(&fixture, id, older).await;

    let (_, job) = run_after_restart(fixture, id).await;

    assert_eq!(job.state, State::Active, "{job:?}");
}

#[tokio::test(start_paused = true)]
async fn a_row_of_another_revision_does_not_open() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_adds(&fixture, 1).await[0];
    let next = sealed_by_hand(&fixture, id, 1);
    put_row(&fixture, id, next).await;

    let (_, job) = run_after_restart(fixture, id).await;

    assert!(unreadable(&job), "{job:?}");
}

#[tokio::test(start_paused = true)]
async fn a_row_opens_only_under_the_revision_its_job_stores() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let ids = paused_adds(&fixture, 2).await;
    let (resealed, stale) = (ids[0], ids[1]);
    for id in ids {
        let job = fixture.state.job(id).await.expect("read").expect("a job");
        let next = JobRecord {
            context_revision: 1,
            ..job
        };
        fixture
            .state
            .commit(vec![StateWrite::put_job(next)])
            .await
            .expect("commit");
    }
    put_row(&fixture, resealed, sealed_by_hand(&fixture, resealed, 1)).await;

    let (fixture, job) = run_after_restart(fixture, stale).await;
    assert!(unreadable(&job), "{job:?}");
    let job = fixture.wait_for_state(resealed, State::Active).await;
    assert_eq!(job.failure_detail(), None);
}

#[tokio::test(start_paused = true)]
async fn a_pause_ends_an_attempt_that_waits_on_the_keychain() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_adds(&fixture, 1).await[0];
    fixture.credentials.set_held(true);

    let fixture = restarted(fixture).await;
    fixture.wait_for_state(id, State::Starting).await;
    fixture.engine.pause(id).await.expect("pause");

    let paused = fixture
        .wait_for(id, |job| matches!(job.state, State::Paused { .. }))
        .await;
    assert_eq!(paused.failure_detail(), None);
    let stopped = within(fixture.engine.stop()).await;
    assert!(stopped.is_some(), "the attempt still waits on the keychain");
    assert_eq!(fixture.protocol.opens(), Vec::new(), "nothing was fetched");
}
