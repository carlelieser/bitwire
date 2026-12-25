//! What a hold of the welcome flow, or of a setup state not yet known,
//! keeps (#596): requests that only choose a view collapse to the latest,
//! and requests that carry something are never dropped and keep their
//! order; on release, all run in arrival order with the superseded views
//! left out. On Tauri's mock runtime with a fake activator; nothing waits
//! on time, and every assertion follows a call that has returned.

use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::activation::{Activation, Trigger};
use bitwire_desktop::add::{self, Destination, Offer, Origin, Pending};
use bitwire_desktop::setup_state::{self, Held, Request, SetupState};
use bitwire_desktop::tray::face::FAILED_VIEW;
use bitwire_desktop::{settings_window, tray};
use tauri::test::MockRuntime;
use tauri::{App, Listener, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::activation::fakes::{FakeActivator, LINK, app_without_windows};
use crate::clock::ManualClock;

const VIEW: &str = "downloading";

fn held(request: Request) -> Held {
    Held {
        request,
        trigger: Trigger::Tray,
    }
}

fn add(text: &str) -> Request {
    Request::Add {
        text: text.to_owned(),
        origin: Origin::Person,
    }
}

/// The Architect's sequence: Settings…, a tab, an add with a link, then Settings… again.
fn architects_sequence() -> [Request; 4] {
    [
        Request::Settings,
        Request::ShowView(VIEW.to_owned()),
        add(LINK),
        Request::Settings,
    ]
}

/// What `state` gives back once it is told the flow is closed, having held `requests`.
fn released(state: &SetupState, requests: impl IntoIterator<Item = Request>) -> Vec<Held> {
    for request in requests {
        assert_eq!(state.hold(held(request)), Ok(()), "not held");
    }
    state.set_open(false)
}

#[test]
fn held_while_the_flow_shows_the_add_keeps_its_link_and_settings_runs_last_in_place_of_the_tab() {
    let state = SetupState::new(Arc::new(ManualClock::new()));
    drop(state.set_open(true));

    let released = released(&state, architects_sequence());

    assert_eq!(released, [held(add(LINK)), held(Request::Settings)]);
}

#[test]
fn held_before_the_page_says_anything_the_views_collapse_the_same_way() {
    let state = SetupState::new(Arc::new(ManualClock::new()));

    let released = released(&state, architects_sequence());

    assert_eq!(released, [held(add(LINK)), held(Request::Settings)]);
}

#[test]
fn a_view_chosen_after_settings_takes_its_place_and_shows_a_download_drops_too() {
    let state = SetupState::new(Arc::new(ManualClock::new()));
    let requests = [
        Request::ShowJob("a".to_owned()),
        Request::Settings,
        Request::ShowView(VIEW.to_owned()),
    ];

    let released = released(&state, requests);

    assert_eq!(released, [held(Request::ShowView(VIEW.to_owned()))]);
}

#[test]
fn adds_are_never_dropped_and_keep_their_order_around_the_views() {
    let state = SetupState::new(Arc::new(ManualClock::new()));
    let requests = [
        add(LINK),
        Request::Settings,
        add(""),
        Request::ShowView(VIEW.to_owned()),
        add("https://a.example/two.iso"),
    ];

    let released = released(&state, requests);

    let expected = [
        held(add(LINK)),
        held(add("")),
        held(Request::ShowView(VIEW.to_owned())),
        held(add("https://a.example/two.iso")),
    ];
    assert_eq!(released, expected);
}

/// Every event of these names the main window hears, as `name payload`, in order.
fn heard_by_main(app: &App<MockRuntime>, names: &[&str]) -> Arc<Mutex<Vec<String>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let main = app.get_webview_window("main").expect("main window");
    for &name in names {
        let heard = Arc::clone(&heard);
        let tag = name.to_owned();
        main.listen(name, move |event| {
            heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(format!("{tag} {}", event.payload()));
        });
    }
    heard
}

/// The Architect's test through the shell: with the main window hidden, an
/// add waits for the flow too.
#[tokio::test]
async fn on_release_the_add_runs_with_its_link_settings_opens_and_the_tab_is_never_shown() {
    let app = app_without_windows(&Arc::new(FakeActivator::default()), &Arc::new(ManualClock::new()));
    setup_state::set_open(app.handle(), true);
    tray::choose(app.handle(), "settings").await.expect("held");
    let view = format!("view:{FAILED_VIEW}");
    tray::choose(app.handle(), &view).await.expect("held");
    let tray = Activation::by(Trigger::Tray);
    add::open(app.handle(), &Offer::by_person(LINK), &tray).expect("held");
    tray::choose(app.handle(), "settings").await.expect("held");

    WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    let heard = heard_by_main(&app, &["add-download", "show-view"]);
    setup_state::set_open(app.handle(), false);

    assert_eq!(app.state::<Pending>().take(Destination::Sheet).text, LINK);
    let told = heard.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(told, ["add-download null"]);
    assert!(app.get_webview_window(settings_window::LABEL).is_some());
}
