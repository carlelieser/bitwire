//! Fuzz target bodies, shared by the cargo-fuzz harness in `fuzz/` and the
//! stable smoke test that runs on every CI platform. Each target checks a
//! property, not just the absence of panics.

use bw_core::api::{Request, frame_len};
use bw_core::checksum::Digest;
use bw_core::filename::sanitize;
use bw_core::job::{Event, JobErrorKind, PauseReason, ResumeScope, State, StepIndex, transition};
use bw_core::locator::Locator;
use bw_core::text::invisible;

/// Every target by name; the names match `fuzz/fuzz_targets/*.rs`.
/// A fuzz target: takes arbitrary bytes, panics on a broken property.
pub type Target = fn(&[u8]);

pub const TARGETS: &[(&str, Target)] = &[
    ("locator", locator),
    ("digest_hex", digest_hex),
    ("rpc_message", rpc_message),
    ("job_events", job_events),
    ("filename", filename),
    ("bencode", crate::torrent::fuzz::bencode),
    ("metainfo", crate::torrent::fuzz::metainfo),
    ("magnet", crate::torrent::fuzz::magnet),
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

const DEVICE_NAMES: [&str; 32] = [
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "CONIN$",
    "CONOUT$",
    "COM0",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT0",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// Invisible characters no context keeps; the joiners are kept where they
/// join, which `invisible::keep` decides.
const INVISIBLE: [char; 13] = [
    '\u{ad}', '\u{200b}', '\u{200e}', '\u{200f}', '\u{2028}', '\u{2029}', '\u{2060}', '\u{2061}', '\u{2062}',
    '\u{2063}', '\u{2064}', '\u{feff}', '\u{180e}',
];

/// Whether `name` is `NAME~N.EXT` as Windows writes a long name's short
/// one: one to six characters of any script, `~`, digits, and an extension
/// of at most three characters.
fn is_short_name(name: &str) -> bool {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let Some((before, number)) = stem.rsplit_once('~') else {
        return false;
    };
    let is_numbered = !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit());
    let is_head = (1..=6).contains(&before.chars().count());
    is_numbered && is_head && extension.chars().count() <= 3
}

/// A sanitized name is a single plain component that is safe on every
/// platform, and sanitizing it again changes nothing.
pub fn filename(data: &[u8]) {
    let cleaned = sanitize(&String::from_utf8_lossy(data));
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    assert!(
        !cleaned.is_empty() && cleaned.len() <= 255,
        "length of {cleaned:?}"
    );
    assert!(!cleaned.contains(['/', '\\']), "separator in {cleaned:?}");
    assert!(!cleaned.chars().any(char::is_control), "control in {cleaned:?}");
    assert!(
        !cleaned.contains(['\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}']),
        "bidi override in {cleaned:?}"
    );
    assert!(
        !cleaned.contains(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}']),
        "bidi isolate in {cleaned:?}"
    );
    assert!(
        !cleaned.ends_with(['.', ' ']),
        "trailing dot or space in {cleaned:?}"
    );
    assert!(!DEVICE_NAMES.contains(&stem.as_str()), "device name {cleaned:?}");
    assert!(!cleaned.contains(INVISIBLE), "invisible character in {cleaned:?}");
    assert_eq!(
        invisible::keep(&cleaned),
        cleaned,
        "rule not idempotent on {cleaned:?}"
    );
    assert!(!is_short_name(&cleaned), "short name {cleaned:?}");
    assert_eq!(sanitize(&cleaned), cleaned, "not a fixed point");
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
