//! A text a server or the system gives a job is of a type only its cut
//! makes (ARCHITECTURE §9.2): within its bound however it is made or read
//! back, and saying whether it was cut.

use bw_core::bounded::{Bounded, Label, Message, OriginText};
use bw_core::log::{LogEvent, LoggedMessage, LoggedOrigin};
use bw_core::ports::{AuthChallenge, DiskFull, JobRecord};
use bw_core::response::ProbeResponse;
use bw_core::text_bounds::{MAX_LABEL_BYTES, MAX_MESSAGE_BYTES, MAX_ORIGIN_BYTES};
use serde_json::json;

#[test]
fn a_text_past_its_bound_is_cut_at_a_character_and_says_so() {
    let cut = Bounded::<5>::cut("abcdé");
    let whole = Bounded::<5>::cut("abcde");

    assert_eq!((cut.as_str(), cut.is_cut()), ("abcd", true));
    assert_eq!((whole.as_str(), whole.is_cut()), ("abcde", false));
}

#[test]
fn a_text_read_back_is_cut_again_and_sent_as_the_text_alone() {
    let long = json!("m".repeat(MAX_LABEL_BYTES + 7));

    let read: Label = serde_json::from_value(long).expect("a label");

    assert_eq!((read.len(), read.is_cut()), (MAX_LABEL_BYTES, true));
    let sent = serde_json::to_value(&read).expect("JSON");
    assert_eq!(sent, json!("m".repeat(MAX_LABEL_BYTES)));
}

#[test]
fn a_stored_answer_from_another_site_is_cut_to_an_origin_as_it_is_read() {
    let stored = json!({ "status": 200, "headers": [], "answeredBy": "h".repeat(2 * MAX_ORIGIN_BYTES) });

    let read: ProbeResponse = serde_json::from_value(stored).expect("a response");

    let answered = read.answered_by.expect("an origin");
    assert_eq!((answered.len(), answered.is_cut()), (MAX_ORIGIN_BYTES, true));
}

#[test]
fn a_log_entry_stored_before_the_bounds_is_cut_as_it_is_read_and_says_so() {
    let long = json!({
        "kind": "retrying",
        "error": "network",
        "message": "m".repeat(MAX_MESSAGE_BYTES * 2),
        "retryAt": 5,
    });
    let short = json!({ "kind": "redirected", "to": "https://example.com" });

    let read: LogEvent = serde_json::from_value(long).expect("an entry");
    let whole: LogEvent = serde_json::from_value(short.clone()).expect("an entry");

    let sent = serde_json::to_value(&read).expect("JSON");
    assert_eq!(sent["message"].as_str().map(str::len), Some(MAX_MESSAGE_BYTES));
    assert_eq!(sent["isCut"], true);
    assert_eq!(serde_json::to_value(&whole).expect("JSON"), short);
}

/// What each text a server or the system gives a job is held as. The
/// bindings name the bounded types, so this compiles only while every such
/// field of a job and of a log entry is one, which only its cut can make.
fn given_texts(job: &JobRecord, full: &DiskFull, asked: &AuthChallenge, answer: &ProbeResponse) {
    let _: Option<&Message> = job.failure.as_ref().map(|failure| &failure.message);
    let _: &Option<Label> = &job.mime;
    let _: &Option<Label> = &full.volume;
    let _: &OriginText = &asked.origin;
    let _: &Option<OriginText> = &answer.answered_by;
}

fn logged_texts(event: &LogEvent) {
    match event {
        LogEvent::Redirected { to } => {
            let _: &LoggedOrigin = to;
        }
        LogEvent::ConnectionFailed { message, .. } | LogEvent::Retrying { message, .. } => {
            let _: &LoggedMessage = message;
        }
        LogEvent::Failed { message, .. } => {
            let _: &Option<LoggedMessage> = message;
        }
        _ => {}
    }
}

/// The compiler is the proof (A-27): the checks above build only while
/// each field is of a bounded type, and only `Bounded::cut` makes one.
#[test]
fn every_text_a_server_or_the_system_gives_is_held_bounded() {
    let given: fn(&JobRecord, &DiskFull, &AuthChallenge, &ProbeResponse) = given_texts;
    let logged: fn(&LogEvent) = logged_texts;

    let _ = (given, logged);
}
