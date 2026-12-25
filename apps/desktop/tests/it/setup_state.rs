//! What asks for the main window while the welcome flow is open waits for
//! it, and is carried out in order when it ends (P-103, P-109; #401), on
//! Tauri's mock runtime with a fake activator.
//!
//! Each test follows the shell's own calls: the page tells it the flow shows
//! or ends (`set_open`), and a tray or menu request arrives meanwhile. Nothing
//! waits on time; every assertion follows a call that has returned.
//!
//! The mock runtime reports every window shown, so a hidden or minimized main
//! window is a missing one here, which sends an add dialog to the branch a
//! hidden one takes (`destination`): the window is made once the request has
//! come, as the page of a window hidden in the tray is still there.

use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::activation::{Activation, Trigger};
use bitwire_desktop::add::window::LABEL as ADD_WINDOW;
use bitwire_desktop::add::{self, Destination, Offer, Pending};
use bitwire_desktop::setup_state::{self, Held, Request, SetupState};
use bitwire_desktop::tray::face::FAILED_VIEW;
use bitwire_desktop::{settings_window, tray};
use tauri::test::MockRuntime;
use tauri::webview::PageLoadEvent;
use tauri::{App, Listener, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::activation::fakes::{FakeActivator, LINK, app, app_without_windows, presented};
use crate::clock::ManualClock;

const OTHER_LINK: &str = "https://a.example/two.iso";
const JOB: &str = "01J0000000000000000000000A";

/// An app with its main window open, and what the shell asked the system to raise.
fn open_app() -> (App<MockRuntime>, Arc<FakeActivator>) {
    let activator = Arc::new(FakeActivator::default());
    (app(&activator), activator)
}

/// An app whose main window is not there, as a hidden one is to the add dialog's routing.
fn app_with_no_main_window() -> App<MockRuntime> {
    app_without_windows(&Arc::new(FakeActivator::default()), &Arc::new(ManualClock::new()))
}

fn make_window(app: &App<MockRuntime>, label: &str) {
    WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .build()
        .expect("window");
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

fn told(heard: &Mutex<Vec<String>>) -> Vec<String> {
    heard.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

async fn choose_job(app: &App<MockRuntime>) {
    let id = format!("job:{JOB}");
    tray::choose(app.handle(), &id).await.expect("job");
}

async fn choose_view(app: &App<MockRuntime>) {
    let id = format!("view:{FAILED_VIEW}");
    tray::choose(app.handle(), &id).await.expect("view");
}

/// What the main window hears of [`choose_job`] then [`choose_view`].
fn job_then_view() -> Vec<String> {
    vec![
        format!("show-job \"{JOB}\""),
        format!("show-view \"{FAILED_VIEW}\""),
    ]
}

fn add_by_the_tray(app: &App<MockRuntime>, text: &str) {
    let tray = Activation::by(Trigger::Tray);
    add::open(app.handle(), &Offer::by_person(text), &tray).expect("asked");
}

fn waiting(app: &App<MockRuntime>, destination: Destination) -> String {
    app.state::<Pending>().take(destination).text
}

#[tokio::test]
async fn the_trays_settings_waits_for_the_flow_which_comes_forward_and_opens_after_done() {
    let (app, activator) = open_app();
    setup_state::set_open(app.handle(), true);

    tray::choose(app.handle(), "settings").await.expect("chosen");

    assert!(app.get_webview_window(settings_window::LABEL).is_none());
    assert!(activator.told().contains(&presented("main", None)));
    setup_state::set_open(app.handle(), false);
    assert!(app.get_webview_window(settings_window::LABEL).is_some());
}

#[test]
fn the_app_menus_settings_waits_for_the_flow_which_comes_forward_and_opens_after_done() {
    let (app, activator) = open_app();
    setup_state::set_open(app.handle(), true);

    let is_ours = settings_window::on_app_menu(app.handle(), settings_window::APP_MENU_ITEM);

    assert!(is_ours);
    assert!(app.get_webview_window(settings_window::LABEL).is_none());
    assert!(!activator.told().is_empty());
    setup_state::set_open(app.handle(), false);
    assert!(app.get_webview_window(settings_window::LABEL).is_some());
}

#[test]
fn an_add_that_would_open_its_own_window_waits_and_opens_as_the_main_windows_sheet() {
    let app = app_with_no_main_window();
    setup_state::set_open(app.handle(), true);

    add_by_the_tray(&app, LINK);

    assert!(app.get_webview_window(ADD_WINDOW).is_none());
    assert_eq!(waiting(&app, Destination::Standalone), "");
    assert_eq!(waiting(&app, Destination::Sheet), "");
    make_window(&app, "main");
    let heard = heard_by_main(&app, &["add-download"]);
    setup_state::set_open(app.handle(), false);
    assert!(app.get_webview_window(ADD_WINDOW).is_none());
    assert_eq!(waiting(&app, Destination::Sheet), LINK);
    assert_eq!(told(&heard), ["add-download null"]);
}

#[test]
fn two_adds_during_the_flow_open_in_order_after_it() {
    let app = app_with_no_main_window();
    setup_state::set_open(app.handle(), true);

    add_by_the_tray(&app, LINK);
    add_by_the_tray(&app, OTHER_LINK);
    make_window(&app, "main");
    let heard = heard_by_main(&app, &["add-download"]);
    setup_state::set_open(app.handle(), false);

    assert_eq!(waiting(&app, Destination::Sheet), format!("{LINK}\n{OTHER_LINK}"));
    assert_eq!(told(&heard).len(), 2);
}

#[tokio::test]
async fn show_job_and_show_view_during_the_flow_are_told_in_order_after_it() {
    let (app, activator) = open_app();
    let heard = heard_by_main(&app, &["show-job", "show-view"]);
    setup_state::set_open(app.handle(), true);

    choose_job(&app).await;
    choose_view(&app).await;

    assert_eq!(told(&heard), Vec::<String>::new());
    assert!(activator.told().contains(&presented("main", None)));
    setup_state::set_open(app.handle(), false);
    assert_eq!(told(&heard), job_then_view());
}

#[tokio::test]
async fn a_reload_during_the_flow_drops_what_waited() {
    let (app, _) = open_app();
    let heard = heard_by_main(&app, &["show-job"]);
    setup_state::set_open(app.handle(), true);
    tray::choose(app.handle(), "settings").await.expect("chosen");
    choose_job(&app).await;

    setup_state::on_page_load(app.handle(), "main", PageLoadEvent::Started);
    setup_state::set_open(app.handle(), false);

    assert!(app.get_webview_window(settings_window::LABEL).is_none());
    assert_eq!(told(&heard), Vec::<String>::new());
}

#[test]
fn a_reload_during_the_flow_drops_an_add_that_waited() {
    let app = app_with_no_main_window();
    setup_state::set_open(app.handle(), true);
    add_by_the_tray(&app, LINK);

    setup_state::on_page_load(app.handle(), "main", PageLoadEvent::Started);
    make_window(&app, "main");
    let heard = heard_by_main(&app, &["add-download"]);
    setup_state::set_open(app.handle(), false);

    assert_eq!(waiting(&app, Destination::Sheet), "");
    assert_eq!(told(&heard), Vec::<String>::new());
}

#[tokio::test]
async fn a_reload_closes_the_state_so_a_request_acts_at_once_until_the_page_says_open_again() {
    let (app, _) = open_app();
    setup_state::set_open(app.handle(), true);

    setup_state::on_page_load(app.handle(), "main", PageLoadEvent::Started);
    tray::choose(app.handle(), "settings").await.expect("at once");

    assert!(app.get_webview_window(settings_window::LABEL).is_some());
}

#[tokio::test]
async fn another_windows_page_start_and_the_main_pages_finish_leave_the_flow_open() {
    let (app, _) = open_app();
    setup_state::set_open(app.handle(), true);
    tray::choose(app.handle(), "settings").await.expect("chosen");

    setup_state::on_page_load(app.handle(), "settings", PageLoadEvent::Started);
    setup_state::on_page_load(app.handle(), "main", PageLoadEvent::Finished);

    assert!(app.get_webview_window(settings_window::LABEL).is_none());
    setup_state::set_open(app.handle(), false);
    assert!(app.get_webview_window(settings_window::LABEL).is_some());
}

#[tokio::test]
async fn with_the_flow_not_open_settings_show_job_and_show_view_act_at_once() {
    let (app, _) = open_app();
    let heard = heard_by_main(&app, &["show-job", "show-view"]);

    tray::choose(app.handle(), "settings").await.expect("settings");
    choose_job(&app).await;
    choose_view(&app).await;

    assert!(app.get_webview_window(settings_window::LABEL).is_some());
    assert_eq!(told(&heard), job_then_view());
}

#[test]
fn with_the_flow_not_open_an_add_that_would_open_its_own_window_does_at_once() {
    let app = app_with_no_main_window();
    make_window(&app, ADD_WINDOW);

    add_by_the_tray(&app, LINK);

    assert_eq!(waiting(&app, Destination::Standalone), LINK);
}

#[test]
fn an_open_main_window_still_shows_the_add_dialog_as_its_sheet_during_the_flow() {
    let (app, _) = open_app();
    setup_state::set_open(app.handle(), true);

    add_by_the_tray(&app, LINK);

    assert!(app.get_webview_window(ADD_WINDOW).is_none());
    assert_eq!(waiting(&app, Destination::Sheet), LINK);
}

#[test]
fn what_waited_is_carried_out_once_whatever_the_state_is_told_next() {
    let state = SetupState::default();
    let held = |request| Held {
        request,
        trigger: Trigger::Tray,
    };
    assert_eq!(state.hold(held(Request::Settings)), Err(held(Request::Settings)));
    assert!(state.set_open(true).is_empty());
    assert_eq!(state.hold(held(Request::ShowJob("a".into()))), Ok(()));
    assert_eq!(state.hold(held(Request::Settings)), Ok(()));

    let released = state.set_open(false);

    assert_eq!(
        released,
        [held(Request::ShowJob("a".into())), held(Request::Settings)]
    );
    assert!(state.set_open(false).is_empty());
    assert!(state.set_open(true).is_empty());
    assert!(state.set_open(false).is_empty());
}
