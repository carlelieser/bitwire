//! Fuzz target bodies, shared by the cargo-fuzz harness in `fuzz/` and the
//! stable smoke test that runs on every CI platform. Each target checks a
//! property, not just the absence of panics.

use bw_core::api::{Request, frame_len};
use bw_core::checksum::Digest;
use bw_core::job::{Event, JobErrorKind, PauseReason, ResumeScope, State, StepIndex, transition};
use bw_core::locator::Locator;

/// Every target by name; the names match `fuzz/fuzz_targets/*.rs`.
/// A fuzz target: takes arbitrary bytes, panics on a broken property.
pub type Target = fn(&[u8]);

pub const TARGETS: &[(&str, Target)] = &[
    ("locator", locator),
    ("digest_hex", digest_hex),
    ("rpc_message", rpc_message),
    ("job_events", job_events),
];

/// Parsing never panics, and a parsed URL or magnet locator parses again
/// from its own text to the same value.
pub fn locator(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let text = match Locator::parse(text) {
        Ok(Locator::Url(url)) => url.to_string(),
        Ok(Locator::Magnet(magnet)) => magnet.as_str().to_owned(),
        _ => return,
    };
    let first = Locator::parse(&text).expect("a locator's own text parses");
    let second = Locator::parse(&first_text(&first)).expect("stable text parses");
    assert_eq!(first, second, "locator text is not a fixed point: {text:?}");
}

fn first_text(locator: &Locator) -> String {
    match locator {
        Locator::Url(url) => url.to_string(),
        Locator::Magnet(magnet) => magnet.as_str().to_owned(),
        Locator::File(path) => path.display().to_string(),
    }
}

/// Hex digests round-trip: what parses prints back as the lowercase input.
pub fn digest_hex(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(digest) = Digest::from_hex(text) {
        assert_eq!(
            digest.to_hex(),
            text.to_ascii_lowercase(),
            "hex did not round-trip"
        );
        assert_eq!(digest.as_bytes().len() * 2, text.len());
    }
}

/// Frame headers never panic, and any JSON-RPC request that decodes
/// survives a serialize/deserialize round trip unchanged.
pub fn rpc_message(data: &[u8]) {
    if let Some(header) = data.first_chunk::<4>() {
        let _ = frame_len(*header);
    }
    let Ok(request) = serde_json::from_slice::<Request>(data) else {
        return;
    };
    let bytes = serde_json::to_vec(&request).expect("a decoded request encodes");
    let again: Request = serde_json::from_slice(&bytes).expect("an encoded request decodes");
    assert_eq!(request, again, "request changed in a round trip");
}

/// Drives one job with events chosen by the input: no transition panics,
/// a rejected event leaves the state alone, and nothing completes without
/// passing through `Verifying`.
pub fn job_events(data: &[u8]) {
    let mut state = State::Queued;
    let mut is_verified = false;
    for &byte in data {
        let Ok((next, _effects)) = transition(state, event(byte)) else {
            continue;
        };
        let passes_verification =
            state == State::Verifying && matches!(next, State::Complete | State::PostProcessing { .. });
        let restarts = matches!(next, State::Queued | State::Starting);
        is_verified = (is_verified || passes_verification) && !restarts;
        assert!(
            next != State::Complete || is_verified,
            "{state:?} completed without verification"
        );
        state = next;
    }
}

fn event(byte: u8) -> Event {
    let step = StepIndex(u16::from(byte >> 6));
    let kind = JobErrorKind::ALL[usize::from(byte) % JobErrorKind::ALL.len()];
    let reason = PauseReason::ALL[usize::from(byte) % PauseReason::ALL.len()];
    let scope = [
        ResumeScope::Job,
        ResumeScope::All,
        ResumeScope::Queue,
        ResumeScope::Answer,
    ][usize::from(byte) % 4];
    match byte % 17 {
        0 => Event::SlotGranted,
        1 => Event::ResolverNeeded,
        2 => Event::Resolved,
        3 => Event::ProbeSucceeded,
        4 => Event::Stalled,
        5 => Event::WaitEnded,
        6 => Event::BytesComplete,
        7 => Event::Verified,
        8 => Event::DigestMismatch {
            has_restarted: byte & 0x80 != 0,
        },
        9 => Event::StepSucceeded { next: step },
        10 => Event::StepsSucceeded,
        11 => Event::StepFailed { step, kind },
        12 => Event::Fatal(kind),
        13 => Event::Pause(reason),
        14 => Event::Resume(scope),
        15 => Event::Retry,
        _ => Event::RefreshSource,
    }
}
