//! `add` when the engine does not answer: a call that times out is not
//! sent again. Its own file, so every test here pauses time.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_core::api::Request;

use crate::support::fake::{serve, welcome};
use crate::support::launcher::{Scripted, run_args, start};

const LINK: &str = "https://example.com/big.iso";

/// Far past the call's deadline, so a run that waited for ever would
/// fail; in paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

#[tokio::test(start_paused = true)]
async fn a_call_that_times_out_is_not_sent_again_and_exits_3() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let answer = Arc::new(move |request: &Request, _: &std::path::Path| {
        seen.lock().expect("asked").push(request.method.clone());
        (request.method == "api.hello").then(|| welcome(request))
    });
    serve(&data, "t", answer);

    let ran = run_args(&["add", LINK], &data, start(Scripted::Nothing, 3));
    let ran = tokio::time::timeout(BOUND, ran)
        .await
        .expect("the run ends by its deadlines");

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (3, "", "error: job.add got no answer within 30 s\n")
    );
    let asked = asked.lock().expect("asked");
    assert_eq!(asked.iter().filter(|method| *method == "job.add").count(), 1);
}
