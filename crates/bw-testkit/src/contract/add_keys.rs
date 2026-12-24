//! `StatePort` add keys: a key reads back with its job and fingerprint, a
//! later write of the job keeps it, no second job may take it, and it goes
//! with its job.

use bw_core::add_key::{AddKey, Fingerprint, HeldKey};
use bw_core::ports::{StateErrorKind, StatePort, StateWrite};

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    let key = AddKey::parse("00112233445566778899aabbccddeeff").expect("a key");
    let other = AddKey::parse("ffeeddccbbaa99887766554433221100").expect("a key");
    let holder = job(880, MAIN, "keyed.iso", "https://example.com/keyed.iso");
    let held = HeldKey {
        key: key.clone(),
        job: holder.id,
        fingerprint: Fingerprint::of(b"the row"),
    };
    commit(state, vec![StateWrite::put_job(holder.clone()), put(&held)]).await;
    let both = [key.clone(), other, key.clone()];
    assert_eq!(
        read(state, &both).await,
        std::slice::from_ref(&held),
        "the held key reads back once"
    );

    let edited = bw_core::ports::JobRecord {
        name: "renamed.iso".to_owned(),
        ..holder
    };
    commit(state, vec![StateWrite::put_job(edited)]).await;
    assert_eq!(
        read(state, &both).await,
        std::slice::from_ref(&held),
        "a later write keeps it"
    );

    no_second_job_takes_it(state, &held, &both).await;

    commit(state, vec![StateWrite::DeleteJob(held.job)]).await;
    assert_eq!(read(state, &both).await, [], "it goes with its job");
}

/// A batch that gives `held`'s key to a second job is refused whole.
async fn no_second_job_takes_it(state: &dyn StatePort, held: &HeldKey, keys: &[AddKey]) {
    let second = job(881, MAIN, "second.iso", "https://example.com/second.iso");
    let taken = HeldKey {
        job: second.id,
        ..held.clone()
    };
    let refused = state.commit(vec![StateWrite::put_job(second), put(&taken)]).await;
    let kind = refused.map_err(|error| error.kind);
    assert_eq!(kind, Err(StateErrorKind::Taken), "no second job takes it");
    assert_eq!(
        read(state, keys).await,
        std::slice::from_ref(held),
        "the refused batch changed nothing"
    );
}

fn put(held: &HeldKey) -> StateWrite {
    StateWrite::PutAddKey {
        job: held.job,
        key: held.key.clone(),
        fingerprint: held.fingerprint,
    }
}

async fn read(state: &dyn StatePort, keys: &[AddKey]) -> Vec<HeldKey> {
    state.held_keys(keys).await.expect("read held keys")
}
