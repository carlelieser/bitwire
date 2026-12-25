//! A call whose caller gave up at the engine's 10 s deadline never reaches
//! the keychain, so calls abandoned behind one that hangs cannot pile up
//! and run once it answers; a call whose caller still waits runs as
//! before, and each caller waits 10 s at most, its time in the queue
//! included (#687). Order: the calls queue on the keychain's one thread in
//! the order they are polled, and the hung call holds that thread until
//! the test releases it, after every abandoned caller has given up.

use std::future::Future;
use std::sync::mpsc;
use std::time::Duration;

use bw_core::ports::CredentialPort;
use bw_core::request::{CredentialRef, Secret};
use tokio::time::Instant;

use super::{Keychain, counted};

/// How long the engine gives each keychain call (ARCHITECTURE §5).
const DEADLINE: Duration = Duration::from_secs(10);

fn reference(name: &str) -> CredentialRef {
    CredentialRef(name.to_owned())
}

/// Holds the keychain's thread, as a call hung on the system does, until
/// the returned sender sends.
fn hang(keychain: &Keychain) -> mpsc::Sender<()> {
    let (release, released) = mpsc::channel::<()>();
    let hung = move || {
        let _ = released.recv();
    };
    assert!(
        keychain.worker.queue(Box::new(hung)),
        "the keychain thread is gone"
    );
    release
}

/// `call` under the deadline the engine puts on each keychain call, and
/// how long its caller waited.
async fn bounded<T>(call: impl Future<Output = T>) -> (Option<T>, Duration) {
    let started = Instant::now();
    let answered = tokio::time::timeout(DEADLINE, call).await.ok();
    (answered, started.elapsed())
}

/// An add's create, then three Retries of it, each deleting the key the
/// timed-out create may have left before any new create, as the engine
/// does: every one fails at exactly 10 s behind a hung call.
#[tokio::test(start_paused = true)]
async fn calls_abandoned_behind_a_hung_one_never_reach_the_keychain() {
    let keychain = Keychain::on("bitwire-test", counted::open);
    let (pending, after) = (reference("pending"), reference("after"));
    let release = hang(&keychain);

    let (created, waited) = bounded(keychain.create(&pending, &Secret::new("key"))).await;
    assert!(created.is_none(), "the create answered behind a hung call");
    assert_eq!(waited, DEADLINE, "the add's wait");
    for retry in 1..=3 {
        let (deleted, waited) = bounded(keychain.delete(&pending)).await;
        assert!(deleted.is_none(), "Retry {retry} answered behind a hung call");
        assert_eq!(waited, DEADLINE, "Retry {retry}'s wait");
    }
    release.send(()).expect("release the hung call");
    let fetched = keychain.fetch(&after).await;

    assert_eq!(fetched, Ok(None));
    assert_eq!(
        counted::reached(),
        ["after"],
        "abandoned calls reached the keychain"
    );
}

#[tokio::test(start_paused = true)]
async fn a_shared_fetch_runs_while_one_caller_waits_and_never_once_none_does() {
    let keychain = Keychain::on("bitwire-test", counted::open);
    let (kept, left) = (reference("kept"), reference("left"));
    let release = hang(&keychain);

    let gave_up = async {
        let (fetched, waited) = bounded(keychain.fetch(&kept)).await;
        for _ in 0..3 {
            let (abandoned, waited) = bounded(keychain.fetch(&left)).await;
            assert_eq!((abandoned, waited), (None, DEADLINE), "an abandoned fetch");
        }
        release.send(()).expect("release the hung call");
        (fetched, waited)
    };
    let (waiting, gave_up) = tokio::join!(keychain.fetch(&kept), gave_up);

    assert_eq!(gave_up, (None, DEADLINE), "the caller that gave up");
    assert_eq!(waiting, Ok(None), "the caller that waited");
    assert_eq!(keychain.fetch(&reference("after")).await, Ok(None));
    let reached = ["kept", "after"];
    assert_eq!(
        counted::reached(),
        reached,
        "the fetches that reached the keychain"
    );
}

#[tokio::test(start_paused = true)]
async fn a_create_and_a_delete_whose_callers_wait_run_once_a_hung_call_ends() {
    let keychain = Keychain::on("bitwire-test", counted::open);
    let (created, deleted) = (reference("created"), reference("deleted"));
    let secret = Secret::new("key");
    let release = hang(&keychain);

    let released = async {
        release.send(()).expect("release the hung call");
    };
    let (stored, removed, ()) = tokio::join!(
        keychain.create(&created, &secret),
        keychain.delete(&deleted),
        released
    );

    assert_eq!((stored, removed), (Ok(()), Ok(())));
    assert_eq!(keychain.fetch(&created).await, Ok(Some(secret)));
    let reached = ["created", "created", "deleted", "created"];
    assert_eq!(counted::reached(), reached, "the calls that reached the keychain");
}
