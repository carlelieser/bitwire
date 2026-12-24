//! Forget job (FEATURES F-7.3): a job that sent headers, cookies, and a
//! sign-in, and was asked to sign in, leaves none of them, nor its link,
//! its name, or the realm it was asked for, in any file of the data folder
//! once it is forgotten; nor does a job that was answered, its last
//! response, its validator, or its search words.
//!
//! Each needle is a value a working store keeps on disk until Forget: the
//! realm in the job's row, the name as a whole search word in the index
//! until `purge` rebuilds it, the ETag in the last response and the
//! validator. The headers, cookie and sign-in sent are only ever inside
//! the sealed context, which the ciphertext check covers.

use bw_app::{AddJob, NewJob};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::request::{RequestContext, Secret};
use bw_testkit::server::{FaultServer, Resource, Scheme, SignIn};
use url::Url;

use crate::support::sign_in::{PASSWORD, PATH, Setup, USER, body, holds, password, stored_bytes};

const REALM: &str = "r3alm-s3ntinel";
const COOKIE: &str = "session=c00k1e-s3ntinel";
const HEADER: &str = "X-H3ader-S3ntinel";
const VALUE: &str = "h3ader-value-s3ntinel";
/// A word `bw_search_words` keeps whole, as `purge.rs` has it.
const WORD: &str = "private-holiday-photos";
const ETAG: &str = "3tag-s3ntinel";

fn answered_path() -> String {
    format!("/files/{WORD}.zip")
}

async fn asking_to_sign_in() -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(body()));
    let sign_in = SignIn {
        realm: REALM.to_owned(),
        ..SignIn::new(&[Scheme::Basic], USER, PASSWORD)
    };
    server.protect(PATH, sign_in);
    let answered = Resource {
        etag: Some(format!("\"{ETAG}\"")),
        ..Resource::new(body())
    };
    server.serve(&answered_path(), answered);
    server
}

fn context() -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new(COOKIE)),
        headers: vec![(HEADER.to_owned(), Secret::new(VALUE))],
        credentials: Some(password("not-the-password")),
        ..RequestContext::default()
    }
}

/// The two jobs, ended: one asked to sign in, its context sealed, and one
/// answered. Gives their ids and links.
async fn ended_jobs(setup: &Setup, server: &FaultServer) -> [(JobId, Url); 2] {
    let link = server.url(PATH);
    let new = NewJob {
        context: context(),
        ..AddJob {
            input: Locator::Url(link.clone()),
            directory: None,
            queue: None,
        }
        .into()
    };
    let asked = setup.engine.add(new).await.expect("add").id;
    setup.ended(asked).await;
    let answered_link = server.url(&answered_path());
    let answered = AddJob {
        input: Locator::Url(answered_link.clone()),
        directory: None,
        queue: None,
    };
    let answered = setup.engine.add(answered).await.expect("add").id;
    assert_eq!(setup.ended(answered).await, State::Complete);
    [(asked, link), (answered, answered_link)]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_job_leaves_nothing_of_its_request_in_the_data_folder() {
    let server = asking_to_sign_in().await;
    let setup = Setup::new().await;
    let [(asked, link), (answered, answered_link)] = ended_jobs(&setup, &server).await;
    let sealed = setup
        .store
        .request_context(asked)
        .await
        .expect("read")
        .expect("a context");
    let stored = stored_bytes(setup.data.path());
    for kept in [REALM, link.as_str(), WORD, ETAG] {
        assert!(holds(&stored, kept), "{kept} is not kept before forget");
    }
    let last = setup.store.last_response(answered).await.expect("read");
    assert!(
        format!("{last:?}").contains(ETAG),
        "the last response holds the ETag"
    );

    setup.engine.forget(asked).await.expect("forget");
    setup.engine.forget(answered).await.expect("forget");

    let stored = stored_bytes(setup.data.path());
    let ciphertext = &sealed.ciphertext;
    let is_sealed_kept = stored
        .windows(ciphertext.len())
        .any(|window| window == ciphertext.as_slice());
    assert!(!is_sealed_kept, "the sealed request context is still on disk");
    for needle in [
        REALM,
        link.as_str(),
        "private.bin",
        answered_link.as_str(),
        WORD,
        ETAG,
    ] {
        assert!(!holds(&stored, needle), "{needle} is still on disk");
    }
}
