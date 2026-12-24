//! `history.retention` (FEATURES F-3.4) when the store cannot read the last
//! place handed out in the completion order: it goes on after the highest
//! place a job holds or the clock belief's marks name, so a job that
//! completes then never falls among the jobs a watch begun before it ages.

use crate::support;

use std::time::Duration;

use bw_core::ports::{StatePort, StateWrite};
use bw_core::retention::Retention;
use support::Setup;
use support::history::{Begin, History, START};

const HOUR: Duration = Duration::from_secs(3_600);

fn mark(key: &str, value: String) -> StateWrite {
    StateWrite::PutSetting {
        key: key.to_owned(),
        value,
    }
}

/// The last run watched a reading begun after place 5 was handed out, and
/// the jobs up to it are gone; the count reads as no number.
#[tokio::test(start_paused = true)]
async fn a_lost_count_goes_on_after_the_place_a_watch_noted() {
    let setup = Setup::default();
    let marks = vec![
        mark("history.pending", format!("{START} {START} 0 5")),
        mark("history.completions", "lost".to_owned()),
    ];
    setup.state.commit(marks).await.expect("marks");
    let history = History::begin(Begin {
        setup,
        ..Begin::new(Retention::Days(7))
    })
    .await;

    let downloaded = history.download().await;
    history.passes_until(HOUR).await;

    assert_eq!(downloaded.completion, Some(6), "after the place noted");
    let job = history.fixture.state.job(downloaded.id).await.expect("read");
    let ages_from = job.expect("listed").ages_from;
    assert_eq!(ages_from, None, "the watch's hold does not age it");
}
