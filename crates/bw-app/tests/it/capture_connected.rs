use std::collections::BTreeMap;
use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, idle};
use bw_app::{AppError, BrowserConnection};
use bw_core::ports::{StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{MemoryState, PausedClock};
use serde_json::{Map, Value, json};

const CHROME_ID: &str = "abcdefghijklmnopabcdefghijklmnop";
const FIREFOX_ID: &str = "extension@bitwire.example";

fn engine_at(state: &Arc<MemoryState>, clock: &Arc<PausedClock>) -> Setup {
    Setup {
        state: Arc::clone(state),
        ..Setup::on_clock(Arc::clone(clock))
    }
}

async fn start(state: &Arc<MemoryState>, clock: &Arc<PausedClock>) -> Fixture {
    Fixture::start_with(engine_at(state, clock), GatedProtocol::open()).await
}

fn connected(entries: &[(&str, i64, &str)]) -> BTreeMap<String, BrowserConnection> {
    let entry = |(browser, at, id): &(&str, i64, &str)| {
        let connection = BrowserConnection {
            last_at: Timestamp(*at),
            extension_id: (*id).to_owned(),
        };
        ((*browser).to_owned(), connection)
    };
    entries.iter().map(entry).collect()
}

async fn put_mark(state: &MemoryState, value: &Value) {
    let write = StateWrite::PutSetting {
        key: "capture.connected".to_owned(),
        value: value.to_string(),
    };
    state.commit(vec![write]).await.expect("store");
}

#[tokio::test(start_paused = true)]
async fn a_connection_is_read_back_after_a_restart() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = start(&state, &clock).await;
    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        connected(&[])
    );

    let noted = fixture.engine.note_browser_connected("chrome", CHROME_ID).await;

    noted.expect("noted");
    drop(fixture);
    let restarted = start(&state, &clock).await;
    let read = restarted.engine.browsers_connected().await.expect("read");
    assert_eq!(read, connected(&[("chrome", 1_000, CHROME_ID)]));
}

#[tokio::test(start_paused = true)]
async fn a_repeated_browser_updates_its_entry_in_place() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = start(&state, &clock).await;
    let engine = &fixture.engine;
    engine
        .note_browser_connected("chrome", CHROME_ID)
        .await
        .expect("note");
    clock.set_wall(1_500);
    engine
        .note_browser_connected("firefox", FIREFOX_ID)
        .await
        .expect("note");
    let other_id = "ponmlkjihgfedcbaponmlkjihgfedcba";

    clock.set_wall(2_000);
    engine
        .note_browser_connected("chrome", other_id)
        .await
        .expect("note");

    let read = engine.browsers_connected().await.expect("read");
    let expected = [("chrome", 2_000, other_id), ("firefox", 1_500, FIREFOX_ID)];
    assert_eq!(read, connected(&expected));
}

#[tokio::test(start_paused = true)]
async fn a_browser_not_on_the_list_counts_as_other() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = start(&state, &clock).await;

    for (at, browser) in (1_000..).zip(["netscape", "Chrome", "", "a browser of 17 names"]) {
        clock.set_wall(at);
        let noted = fixture.engine.note_browser_connected(browser, CHROME_ID).await;
        noted.expect(browser);
    }

    let read = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(read, connected(&[("other", 1_003, CHROME_ID)]));
}

#[tokio::test(start_paused = true)]
async fn at_most_sixteen_entries_are_kept_and_the_oldest_goes() {
    let state = Arc::new(MemoryState::default());
    let entries = (0..16).map(|n| {
        (
            format!("b{n:02}"),
            json!({ "lastAt": n, "extensionId": CHROME_ID }),
        )
    });
    put_mark(&state, &Value::Object(entries.collect::<Map<_, _>>())).await;
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = start(&state, &clock).await;

    fixture
        .engine
        .note_browser_connected("edge", CHROME_ID)
        .await
        .expect("note");

    let read = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(read.len(), 16);
    assert!(!read.contains_key("b00"), "the oldest was dropped");
    assert_eq!(read["edge"].last_at, Timestamp(1_000));
}

#[tokio::test(start_paused = true)]
async fn an_extension_id_that_is_not_one_is_refused_without_quoting_it() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let too_long = format!("{}@example.org", "a".repeat(69));
    let ids = [
        "",
        "abcdefghijklmnopabcdefghijklmnoq",
        "abcdefghijklmnopabcdefghijklmno",
        "abcdefghijklmnopabcdefghijklmnopa",
        "{3f2504e0-4f89-11d3-9a0c-0305e82c330}",
        "{3f2504e0-4f89-11d3-9a0c-0305e82c33g1}",
        "3f2504e0-4f89-11d3-9a0c-0305e82c3301",
        "not an id",
        "a@b@c",
        "extension@",
        "add+on@example.org",
        "ex tension@example.org",
        too_long.as_str(),
    ];

    for id in ids {
        let refused = fixture.engine.note_browser_connected("chrome", id).await;

        let Err(AppError::InvalidInput(reason)) = refused else {
            panic!("{id:?} was not refused: {refused:?}");
        };
        assert!(id.is_empty() || !reason.contains(id), "{reason}");
    }
    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        connected(&[])
    );
}

#[tokio::test(start_paused = true)]
async fn the_extension_ids_browsers_give_are_accepted() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let longest = format!("{}@example.org", "a".repeat(68));
    let ids = [
        ("chrome", CHROME_ID),
        ("edge", "pppppppppppppppppppppppppppppppp"),
        ("firefox", FIREFOX_ID),
        ("brave", "my_add-on.beta@team.example-1.org"),
        ("opera", "@example.org"),
        ("vivaldi", longest.as_str()),
        ("other", "{3F2504E0-4f89-11d3-9a0c-0305e82c3301}"),
    ];

    for (browser, id) in ids {
        let noted = fixture.engine.note_browser_connected(browser, id).await;
        noted.expect(id);
    }

    let read = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(read.len(), ids.len());
}

#[tokio::test(start_paused = true)]
async fn two_browsers_connecting_at_once_are_both_kept() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    port.hold_next_read_of_setting("capture.connected");
    let engine = fixture.engine.clone();
    let first = tokio::spawn(async move { engine.note_browser_connected("chrome", CHROME_ID).await });
    port.read_held().await;

    let engine = fixture.engine.clone();
    let second = tokio::spawn(async move { engine.note_browser_connected("firefox", FIREFOX_ID).await });
    idle().await;
    port.release();

    first.await.expect("the first ran").expect("noted");
    second.await.expect("the second ran").expect("noted");
    let read = fixture.engine.browsers_connected().await.expect("read");
    let browsers: Vec<&str> = read.keys().map(String::as_str).collect();
    assert_eq!(browsers, ["chrome", "firefox"]);
}

#[tokio::test(start_paused = true)]
async fn a_mark_the_store_cannot_read_counts_as_none_and_is_mended() {
    let state = Arc::new(MemoryState::default());
    let sentinel = "SENTINEL-7f3";
    put_mark(
        &state,
        &json!({ "chrome": { "lastAt": "soon", "extensionId": sentinel } }),
    )
    .await;
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = start(&state, &clock).await;
    let mut warnings = fixture.engine.warnings();

    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        connected(&[])
    );
    let warning = warnings.try_recv().expect("a warning");
    assert!(warning.starts_with("capture.connected "), "{warning}");
    assert!(!warning.contains(sentinel), "{warning}");

    fixture
        .engine
        .note_browser_connected("edge", CHROME_ID)
        .await
        .expect("note");
    let read = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(read, connected(&[("edge", 1_000, CHROME_ID)]));
}

#[tokio::test(start_paused = true)]
async fn a_connection_the_engine_would_not_have_written_is_left_out() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    put_mark(
        &state,
        &json!({
            "netscape": { "lastAt": 1_000, "extensionId": CHROME_ID },
            "chrome": { "lastAt": 1_000, "extensionId": "not an id" },
            "firefox": { "lastAt": 1_000, "extensionId": FIREFOX_ID },
        }),
    )
    .await;
    let fixture = start(&state, &clock).await;

    let read = fixture.engine.connected_browsers().await.expect("read");

    assert_eq!(read.len(), 1);
    assert_eq!(read["firefox"].extension_id, FIREFOX_ID);
    let raw = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(
        raw.len(),
        3,
        "the raw read keeps them until a connection mends the mark"
    );
}
