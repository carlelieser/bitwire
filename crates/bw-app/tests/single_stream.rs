//! A source that cannot be asked for pieces sends one body per attempt
//! (ARCHITECTURE §7.6). Its content digest is the whole file's only when
//! that body starts at byte 0: a body of unknown size resumed from a later
//! byte covers only the rest, and a good file completes, checked against
//! the first body's digest.

mod support;

use std::sync::{Arc, Mutex};

use bw_core::checksum::ChecksumScope;
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_32;
use support::served::{Fixture, Served, Setup, UNIT, body};
use support::within;

/// `len` bytes of unknown size that the server still sends from any byte,
/// each body with the digest of its content to the end.
fn resumable(len: u64) -> Served {
    Served {
        is_size_known: false,
        has_ranges_without_size: true,
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), Vec::new())
    }
}

fn placed(fixture: &Fixture) -> Option<Vec<u8>> {
    fixture.storage.file(&fixture.target())
}

#[tokio::test(start_paused = true)]
async fn a_body_of_unknown_size_paused_and_resumed_completes() {
    let protocol = Arc::new(Served {
        gate_at: 2 * UNIT,
        ..resumable(4 * UNIT)
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());

    fixture.engine.pause(id).await.expect("pause");
    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");

    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete, "{done:?}");
    assert_eq!(protocol.opens(), [0, 2 * UNIT], "the body did not resume");
    let whole = done
        .checksums
        .iter()
        .find(|checksum| checksum.scope == ChecksumScope::WholeFile);
    assert!(
        whole.is_some_and(|whole| whole.is_verified()),
        "{:?}",
        done.checksums
    );
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}

/// The resumed body spoils its first byte. The first body's digest still
/// holds for the file the validator matched, so the file fails it and is
/// downloaded again from byte 0.
#[tokio::test(start_paused = true)]
async fn a_resumed_body_is_checked_against_the_first_bodys_digest() {
    let protocol = Arc::new(Served {
        gate_at: 2 * UNIT,
        bad_bytes_at: Mutex::new(vec![2 * UNIT]),
        ..resumable(4 * UNIT)
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());

    fixture.engine.pause(id).await.expect("pause");
    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");

    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete, "{done:?}");
    assert_eq!(done.mismatch_restarts, 1, "the spoiled file was not caught");
    assert_eq!(protocol.opens(), [0, 2 * UNIT, 0]);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}

/// The one connection drops at byte 2U; the next attempt resumes there.
#[tokio::test(start_paused = true)]
async fn a_body_of_unknown_size_dropped_mid_way_completes() {
    let protocol = Arc::new(Served {
        fail_at: 2 * UNIT,
        ..resumable(4 * UNIT)
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete, "{done:?}");
    assert_eq!(protocol.opens(), [0, 2 * UNIT], "the body did not resume");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}
