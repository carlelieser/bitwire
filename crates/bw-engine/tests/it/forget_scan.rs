//! Forget job (FEATURES F-7.3): a job that sent headers, cookies, and a
//! sign-in, and was asked to sign in, leaves none of them, nor its link,
//! its name, or the realm it was asked for, in any file of the data folder
//! once it is forgotten.

use bw_app::{AddJob, NewJob};
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::request::{RequestContext, Secret};
use bw_testkit::server::{FaultServer, Resource, Scheme, SignIn};

use crate::support::sign_in::{PASSWORD, PATH, Setup, USER, body, holds, password, stored_bytes};

const REALM: &str = "r3alm-s3ntinel";
const COOKIE: &str = "session=c00k1e-s3ntinel";
const HEADER: &str = "X-H3ader-S3ntinel";
const VALUE: &str = "h3ader-value-s3ntinel";

async fn asking_to_sign_in() -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(body()));
    let sign_in = SignIn {
        realm: REALM.to_owned(),
        ..SignIn::new(&[Scheme::Basic], USER, PASSWORD)
    };
    server.protect(PATH, sign_in);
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

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_job_leaves_nothing_of_its_request_in_the_data_folder() {
    let server = asking_to_sign_in().await;
    let setup = Setup::new().await;
    let link = server.url(PATH);
    let job = AddJob {
        input: Locator::Url(link.clone()),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: context(),
        ..job.into()
    };
    let id = setup.engine.add(new).await.expect("add").id;
    setup.ended(id).await;
    let sealed = setup
        .store
        .request_context(id)
        .await
        .expect("read")
        .expect("a context");
    let stored = stored_bytes(setup.data.path());
    assert!(holds(&stored, REALM), "the realm it was asked for is kept");
    assert!(holds(&stored, link.as_str()), "the link is kept");

    setup.engine.forget(id).await.expect("forget");

    let stored = stored_bytes(setup.data.path());
    let ciphertext = &sealed.ciphertext;
    let is_sealed_kept = stored
        .windows(ciphertext.len())
        .any(|window| window == ciphertext.as_slice());
    assert!(!is_sealed_kept, "the sealed request context is still on disk");
    for needle in [REALM, COOKIE, HEADER, VALUE, USER, link.as_str(), "private.bin"] {
        assert!(!holds(&stored, needle), "{needle} is still on disk");
    }
}
