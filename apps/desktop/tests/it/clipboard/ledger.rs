use std::time::{Duration, Instant};

use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::clipboard::ledger::{Ledger, REOFFER};
use bw_core::ports::ClockPort;

use crate::clock::ManualClock;

/// An instant to count from, taken from the test clock.
fn origin() -> Instant {
    ManualClock::new().now()
}

fn link(name: &str) -> CopiedLink {
    CopiedLink {
        url: format!("https://a.example/{name}"),
        filename: name.to_owned(),
        host: "a.example".to_owned(),
    }
}

fn names(links: &[CopiedLink]) -> Vec<&str> {
    links.iter().map(|link| link.filename.as_str()).collect()
}

const NO_JOB: fn(&str) -> bool = |_| false;

#[test]
fn a_link_is_offered_the_first_time() {
    let mut ledger = Ledger::default();

    assert_eq!(
        ledger.fresh(vec![link("a.iso")], origin(), NO_JOB),
        [link("a.iso")]
    );
}

#[test]
fn a_link_is_not_offered_again_within_ten_minutes() {
    let (mut ledger, start) = (Ledger::default(), origin());
    ledger.fresh(vec![link("a.iso")], start, NO_JOB);

    let again = ledger.fresh(
        vec![link("a.iso")],
        start + REOFFER - Duration::from_secs(1),
        NO_JOB,
    );

    assert_eq!(again, []);
}

#[test]
fn a_link_is_offered_again_once_ten_minutes_have_passed_and_it_was_forgotten() {
    let (mut ledger, start) = (Ledger::default(), origin());
    ledger.fresh(vec![link("a.iso")], start, NO_JOB);

    ledger.forget_expired(start + REOFFER - Duration::from_secs(1));
    assert_eq!(ledger.fresh(vec![link("a.iso")], start + REOFFER, NO_JOB), []);
    ledger.forget_expired(start + REOFFER);
    assert_eq!(
        ledger.fresh(vec![link("a.iso")], start + REOFFER, NO_JOB),
        [link("a.iso")]
    );
}

#[test]
fn ten_minutes_count_from_the_last_offer_not_from_a_copy_that_was_not_offered() {
    let (mut ledger, start) = (Ledger::default(), origin());
    ledger.fresh(vec![link("a.iso")], start, NO_JOB);
    ledger.fresh(vec![link("a.iso")], start + Duration::from_secs(300), NO_JOB);

    ledger.forget_expired(start + REOFFER);
    assert_eq!(
        ledger.fresh(vec![link("a.iso")], start + REOFFER, NO_JOB),
        [link("a.iso")]
    );
}

#[test]
fn a_link_a_job_has_is_not_offered_and_not_counted_as_offered() {
    let (mut ledger, start) = (Ledger::default(), origin());
    let input = link("a.iso").url;

    assert_eq!(ledger.fresh(vec![link("a.iso")], start, |url| url == input), []);
    assert_eq!(ledger.fresh(vec![link("a.iso")], start, NO_JOB), [link("a.iso")]);
}

#[test]
fn of_several_links_the_rest_are_offered_when_some_were() {
    let (mut ledger, start) = (Ledger::default(), origin());
    ledger.fresh(vec![link("a.iso")], start, NO_JOB);

    let fresh = ledger.fresh(vec![link("a.iso"), link("b.iso")], start, NO_JOB);

    assert_eq!(names(&fresh), ["b.iso"]);
}

#[test]
fn a_cleared_ledger_offers_every_link_again() {
    let (mut ledger, start) = (Ledger::default(), origin());
    ledger.fresh(vec![link("a.iso")], start, NO_JOB);

    ledger.clear();

    assert_eq!(ledger.fresh(vec![link("a.iso")], start, NO_JOB), [link("a.iso")]);
}
