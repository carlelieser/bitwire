//! Plugin log lines (PLUGINS §3.2): redacted, cut to size, and bounded
//! per call and per plugin.

use crate::support::guest::{DATA, Guest, RESULT};
use crate::support::host::{Harness, request};
use bw_plugin_host::logs::{LINES_PER_CALL, MAX_LINE_BYTES, redacted};

#[test]
fn urls_are_cut_to_their_origin() {
    let line =
        redacted("GET https://user:secret@example.com:8443/a/b?token=x failed (see \"http://x.test/p\")");

    assert_eq!(line, "GET https://example.com:8443 failed (see http://x.test");
}

#[test]
fn unshown_characters_are_left_out_and_long_lines_are_cut() {
    assert_eq!(redacted("a\nb\u{1b}[31mc"), "ab[31mc");
    let long = "é".repeat(MAX_LINE_BYTES);
    let cut = redacted(&long);
    let kept = cut.strip_suffix('…').expect("a cut line ends in an ellipsis");
    assert!(cut.len() <= MAX_LINE_BYTES, "the ellipsis fits within the limit");
    assert_eq!(
        kept,
        "é".repeat((MAX_LINE_BYTES - 3) / 2),
        "cut on a character boundary"
    );
    let fits = "a".repeat(MAX_LINE_BYTES);
    assert_eq!(redacted(&fits), fits, "a line at the limit is not cut");
}

#[test]
fn a_message_cannot_forge_a_line_or_reorder_one() {
    let forged = redacted("done\n2026-01-01 error engine: disk full\u{2028}x");
    assert_eq!(forged, "done2026-01-01 error engine: disk fullx");
    assert_eq!(redacted("\u{202e}exe.gnp a\u{200b}b\u{2066}c"), "exe.gnp abc");
}

#[tokio::test]
async fn a_call_keeps_its_share_of_lines_then_says_how_many_it_dropped() {
    let harness = Harness::new();
    let message = "fetching https://example.com/private?token=1";
    let guest = Guest::new().data(DATA, message);
    let write = guest.import("bitwire:plugin/log", "write");
    let len = message.len();
    let body = format!(
        "(local i32)\n(loop (call {write} (i32.const 2) (i32.const {DATA}) (i32.const {len}))\n \
         (local.set 1 (i32.add (local.get 1) (i32.const 1)))\n (br_if 0 (i32.lt_u (local.get 1) (i32.const 150))))\n \
         i32.const {RESULT}"
    );
    let guest = guest.body("resolver@1.0.0-rc.1|resolve", &body);
    let mut instance = harness.start(&guest.build(), "", &[]).await.expect("starts");

    instance
        .resolve(&request())
        .await
        .expect("no fault")
        .expect("resolved");

    let lines = harness.log();
    assert_eq!(lines.len(), LINES_PER_CALL + 1);
    assert!(
        lines[..LINES_PER_CALL]
            .iter()
            .all(|line| line.message == "fetching https://example.com")
    );
    assert_eq!(
        lines[LINES_PER_CALL].message,
        "further lines of this call dropped after 100"
    );
    assert!(lines.iter().all(|line| line.source == "releases"));
}
