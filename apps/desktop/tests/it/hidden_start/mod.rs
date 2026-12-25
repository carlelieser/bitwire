//! A start with or without `--hidden` (ARCHITECTURE §10.1), on Tauri's mock
//! runtime with a fake activator, a fake tray host and a manual clock: a
//! normal start shows the main window once its page has loaded, or after
//! 10 s without that; a hidden start asks the tray host at setup and stays
//! hidden with one, or waits 10 s for one and shows the window if none
//! came; the first showing carries the start's token and asks for no
//! attention; a request before it shows the window once; and a second
//! start ignores `--hidden`.

mod arguments;
mod early;
mod showing;
mod tray;
mod waiting;

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bitwire_desktop::activation::{Activator, Given, WindowActivator};
use bitwire_desktop::add;
use bitwire_desktop::launch::HIDDEN;
use bitwire_desktop::tray::Tray;
use bitwire_desktop::{Dock, FirstAppearance, TrayHost, before_first_appearance};
use bw_core::ports::ClockPort;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager};

use crate::activation::fakes::{FakeActivator, START, app_on, arguments};
use crate::clock::ManualClock;

/// The runtime this test process's async work runs on: one thread, so a
/// task the clock wakes runs before the clock moves again, and nothing runs
/// beside the test. Set once per process (nextest runs each test in a
/// process of its own), before anything spawns.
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

/// Runs `work` to its end on [`one_thread`].
pub(super) fn block_on<F: Future>(work: F) -> F::Output {
    one_thread().block_on(work)
}

/// Further than any wait of a start: the clock moving there means something
/// waited that should not have.
const NEVER: Duration = Duration::from_secs(3_600);

/// A tray host there from the start, coming after a time on the start's
/// clock, or never coming.
pub(super) struct FakeHost {
    is_present: bool,
    comes_after: Duration,
    clock: Arc<ManualClock>,
    asked: AtomicUsize,
}

#[async_trait]
impl TrayHost for FakeHost {
    async fn is_present(&self) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.is_present
    }

    async fn appeared(&self) {
        self.clock.sleep(self.comes_after).await;
    }
}

/// An app this start runs, with its main window created and not yet shown.
pub(super) struct Started {
    pub(super) activator: Arc<FakeActivator>,
    pub(super) clock: Arc<ManualClock>,
    pub(super) app: App<MockRuntime>,
}

impl Started {
    pub(super) fn first(&self) -> tauri::State<'_, FirstAppearance> {
        self.app.state::<FirstAppearance>()
    }

    /// Setup, with a tray host there or coming after `comes_after`.
    pub(super) fn set_up(&self, is_present: bool, comes_after: Duration) -> Arc<FakeHost> {
        let host = Arc::new(FakeHost {
            is_present,
            comes_after,
            clock: Arc::clone(&self.clock),
            asked: AtomicUsize::new(0),
        });
        before_first_appearance(self.app.handle(), Arc::clone(&host) as Arc<dyn TrayHost>);
        host
    }

    /// Setup on a desktop with a tray host.
    pub(super) fn set_up_with_tray(&self) -> Arc<FakeHost> {
        self.set_up(true, NEVER)
    }

    /// When the window would show anyway, if a wait for it was armed.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.first().deadline()
    }

    /// Runs the start's clock until its wait before showing anyway is
    /// over; the times it moved to. It fails, never hangs, if a wait goes
    /// on past any the start has.
    pub(super) fn run_out(&self) -> Vec<Duration> {
        let mut waits = Vec::new();
        let first = self.first();
        let settled = self.clock.run(first.settled(), |wake| {
            assert!(wake < NEVER, "waited for ever: {wake:?}");
            waits.push(wake);
        });
        block_on(settled);
        waits
    }

    pub(super) fn dock_is_shown(&self) -> bool {
        self.app.state::<Dock>().is_shown()
    }
}

fn first_appearance(is_hidden: bool, given: Given, clock: &Arc<ManualClock>) -> FirstAppearance {
    let argv = if is_hidden {
        arguments(&[START, HIDDEN])
    } else {
        arguments(&[START])
    };
    let timer: Arc<dyn ClockPort> = Arc::clone(clock) as _;
    FirstAppearance::for_start(&argv, given, timer)
}

/// A start, `--hidden` or not, given `given`.
pub(super) fn start(is_hidden: bool, given: Given) -> Started {
    one_thread();
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = app_on(&activator, &clock);
    app.manage(first_appearance(is_hidden, given, &clock));
    app.manage(add::Pending::default());
    Started {
        activator,
        clock,
        app,
    }
}

/// A normal start whose windows the app has not created yet, as between
/// building the app and its `Ready`.
pub(super) fn start_before_its_windows() -> Started {
    one_thread();
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    let system: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(&activator) as _;
    let timer: Arc<dyn ClockPort> = Arc::clone(&clock) as _;
    app.manage(Activator::new(system, timer));
    app.manage(first_appearance(false, Given::None, &clock));
    app.manage(add::Pending::default());
    Started {
        activator,
        clock,
        app,
    }
}

pub(super) fn normal() -> Started {
    start(false, Given::None)
}

pub(super) fn hidden() -> Started {
    start(true, Given::None)
}
