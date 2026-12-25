//! Before the page's first `setup_state` the shell does not know whether the
//! welcome flow shows, and holds what opens a view as it does while the flow
//! is open, until the page answers or 10 s have passed since it loaded
//! (#596), on Tauri's mock runtime with a fake activator and a manual clock.
//!
//! The runtime has one thread and the clock moves only where a test moves
//! it, so the deadline's task runs before the clock moves again.

use std::future::Future;
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use bitwire_desktop::activation::Trigger;
use bitwire_desktop::logged;
use bitwire_desktop::setup_state::{self, Held, PATIENCE, Request, SetupState};
use bitwire_desktop::{settings_window, tray};
use bw_core::ports::ClockPort;
use tauri::test::MockRuntime;
use tauri::webview::PageLoadEvent;
use tauri::{App, Listener, Manager};

use crate::activation::fakes::{FakeActivator, app_on, presented};
use crate::clock::ManualClock;

/// The runtime this test process's async work runs on, set once before
/// anything spawns (nextest runs each test in a process of its own).
fn one_thread() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        tauri::async_runtime::set(runtime.handle().clone());
        runtime
    })
}

fn block_on<F: Future>(work: F) -> F::Output {
    one_thread().block_on(work)
}

struct Page {
    app: App<MockRuntime>,
    activator: Arc<FakeActivator>,
    clock: Arc<ManualClock>,
}

impl Page {
    /// An app whose main page has just started: nothing is known of the flow.
    fn started() -> Self {
        one_thread();
        let activator = Arc::new(FakeActivator::default());
        let clock = Arc::new(ManualClock::new());
        let page = Self {
            app: app_on(&activator, &clock),
            activator,
            clock,
        };
        page.load(PageLoadEvent::Started);
        page
    }

    fn load(&self, event: PageLoadEvent) {
        setup_state::on_page_load(self.app.handle(), "main", event);
    }

    fn says(&self, is_open: bool) {
        setup_state::set_open(self.app.handle(), is_open);
    }

    async fn press(&self, id: &str) -> Result<tray::Chosen, String> {
        tray::choose(self.app.handle(), id).await
    }

    fn has_settings(&self) -> bool {
        self.app.get_webview_window(settings_window::LABEL).is_some()
    }

    /// Lets `duration` pass on the clock, ending any wait that is due.
    fn pass(&self, duration: Duration) {
        block_on(self.clock.run(self.clock.sleep(duration), |_| ()));
    }

    /// Moves the clock to each time the deadline waits to end, until it
    /// does not wait; the times it moved to.
    fn run_out(&self) -> Vec<Duration> {
        let mut waits = Vec::new();
        let state = self.app.state::<SetupState>();
        let settled = state.settled();
        block_on(self.clock.run(settled, |wake| waits.push(wake)));
        waits
    }
}

/// The lines the shell writes, once `logged` writes here.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn start() -> Self {
        let captured = Self::default();
        logged::write_to(Box::new(captured.clone()));
        captured
    }

    fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_settings_press_before_any_setup_state_waits_while_the_flow_shows_and_opens_when_it_closes() {
    let page = Page::started();

    block_on(page.press("settings")).expect("held");

    assert!(!page.has_settings());
    assert!(page.activator.told().contains(&presented("main", None)));
    page.says(true);
    assert!(!page.has_settings());
    page.says(false);
    assert!(page.has_settings());
}

#[test]
fn a_settings_press_before_any_setup_state_opens_on_the_first_one_that_says_closed() {
    let page = Page::started();
    block_on(page.press("settings")).expect("held");

    page.says(false);

    assert!(page.has_settings());
}

#[test]
fn open_bitwire_shows_the_window_at_once_before_any_setup_state_and_holds_nothing() {
    let page = Page::started();

    block_on(page.press("show")).expect("shown");

    assert!(page.activator.told().contains(&presented("main", None)));
    page.says(false);
    assert!(!page.has_settings());
}

#[test]
fn quit_before_any_setup_state_quits_at_once_and_holds_nothing() {
    let page = Page::started();

    let chosen = block_on(page.press("quit"));

    assert_eq!(chosen, Ok(tray::Chosen::Quit));
    assert_eq!(page.app.state::<SetupState>().set_open(false), Vec::<Held>::new());
}

#[test]
fn with_no_setup_state_10_s_after_the_page_loaded_settings_opens_and_the_log_says_so() {
    let page = Page::started();
    let captured = Captured::start();
    page.pass(Duration::from_secs(4));
    page.load(PageLoadEvent::Finished);
    block_on(page.press("settings")).expect("held");

    let waits = page.run_out();

    assert_eq!(waits, [Duration::from_secs(4) + PATIENCE]);
    assert!(page.has_settings());
    assert_eq!(captured.lines(), ["bitwire: setup_state_timeout"]);
}

#[test]
fn a_setup_state_open_before_the_deadline_keeps_a_press_waiting_past_it() {
    let page = Page::started();
    let captured = Captured::start();
    page.load(PageLoadEvent::Finished);
    block_on(page.press("settings")).expect("held");
    page.says(true);

    let waits = page.run_out();

    assert_eq!(waits, Vec::<Duration>::new());
    assert!(!page.has_settings());
    assert_eq!(captured.lines(), Vec::<String>::new());
    page.says(false);
    assert!(page.has_settings());
}

#[test]
fn a_reload_makes_the_state_unknown_and_ends_the_deadline_of_the_page_before() {
    let page = Page::started();
    page.load(PageLoadEvent::Finished);
    page.says(false);

    page.load(PageLoadEvent::Started);
    block_on(page.press("settings")).expect("held");

    assert!(!page.has_settings());
    page.pass(PATIENCE);
    assert!(!page.has_settings());
    page.load(PageLoadEvent::Finished);
    let waits = page.run_out();
    assert_eq!(waits, [PATIENCE + PATIENCE]);
    assert!(page.has_settings());
}

#[test]
fn a_state_new_at_launch_holds_what_it_is_given_until_the_page_says_closed() {
    let state = SetupState::new(Arc::new(ManualClock::new()));
    let held = Held {
        request: Request::Settings,
        trigger: Trigger::Tray,
    };

    assert_eq!(state.hold(held.clone()), Ok(()));

    assert_eq!(state.set_open(false), [held]);
}

#[test]
fn the_deadline_waits_for_the_page_to_load_not_for_the_launch() {
    let page = Page::started();
    block_on(page.press("settings")).expect("held");
    page.pass(PATIENCE + PATIENCE);

    let waits = page.run_out();

    assert_eq!(waits, Vec::<Duration>::new());
    assert!(!page.has_settings());
}

/// Counts what the main window hears of a view, to show nothing leaks out.
#[test]
fn a_view_press_waits_like_settings_and_is_told_to_the_page_when_it_says_closed() {
    let page = Page::started();
    let heard = Arc::new(AtomicUsize::new(0));
    let main = page.app.get_webview_window("main").expect("main window");
    let counter = Arc::clone(&heard);
    main.listen("show-view", move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let id = format!("view:{}", tray::face::FAILED_VIEW);

    block_on(page.press(&id)).expect("held");

    assert_eq!(heard.load(Ordering::SeqCst), 0);
    page.says(false);
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}
