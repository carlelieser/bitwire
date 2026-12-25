//! A start with or without `--hidden` (ARCHITECTURE §10.1), on Tauri's mock
//! runtime with a fake activator, a fake tray host and a manual clock: a
//! normal start shows the main window once its page has loaded, or after
//! 10 s without that; a hidden start keeps it hidden in the tray; a window
//! hidden there comes back 10 s after no tray host is there, unless one is
//! by then; the first showing carries the start's token and asks for no
//! attention; a request before it shows the window once; and a second
//! start ignores `--hidden`.

mod arguments;
mod early;
mod hosts;
mod opened;
mod rules;
mod showing;
mod tray;
mod unbuilt;
mod waiting;

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bitwire_desktop::activation::{Activator, Given, WindowActivator};
use bitwire_desktop::add;
use bitwire_desktop::launch::HIDDEN;
use bitwire_desktop::tray::Tray;
use bitwire_desktop::tray::built::follow_host;
use bitwire_desktop::{Dock, FirstAppearance, TrayHost, TrayWatch, before_first_appearance};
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

/// How many turns of the runtime a step may take with the clock standing
/// still before the test counts it as stuck.
const STILL_TURNS: usize = 64;

/// A tray host a test drives, which knows when it has told all it will.
pub(super) trait TestHost: TrayHost {
    fn has_told_all(&self) -> bool;
}

/// A tray host that answers as told: each answer, there or not, at its time
/// on the start's clock, then nothing more.
pub(super) struct FakeHost {
    answers: Vec<(Duration, bool)>,
    told: AtomicUsize,
    clock: Arc<ManualClock>,
}

impl TestHost for FakeHost {
    fn has_told_all(&self) -> bool {
        self.told.load(Ordering::SeqCst) >= self.answers.len()
    }
}

#[async_trait]
impl TrayHost for FakeHost {
    async fn next(&self) -> bool {
        let told = self.told.load(Ordering::SeqCst);
        let Some(&(at, is_present)) = self.answers.get(told) else {
            return std::future::pending().await;
        };
        self.clock.sleep(at.saturating_sub(self.clock.elapsed())).await;
        self.told.store(told + 1, Ordering::SeqCst);
        is_present
    }
}

/// An app this start runs, with its main window created and not yet shown.
pub(super) struct Started {
    pub(super) activator: Arc<FakeActivator>,
    pub(super) clock: Arc<ManualClock>,
    pub(super) app: App<MockRuntime>,
    host: Mutex<Option<Arc<dyn TestHost>>>,
}

impl Started {
    pub(super) fn first(&self) -> tauri::State<'_, FirstAppearance> {
        self.app.state::<FirstAppearance>()
    }

    /// Setup, with a tray host that answers `answers`: whether one is
    /// there, each at its time in seconds.
    pub(super) fn set_up(&self, answers: &[(u64, bool)]) {
        self.set_up_on(self.host_answering(answers));
    }

    /// The setup's tray step after the tray icon was `built`, or not.
    pub(super) fn set_up_after_tray(
        &self,
        built: tauri::Result<()>,
        answers: &[(u64, bool)],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let host = self.host_answering(answers);
        follow_host(self.app.handle(), built, || {
            *self.host.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(Arc::clone(&host) as Arc<dyn TestHost>);
            host as Arc<dyn TrayHost>
        })
    }

    fn host_answering(&self, answers: &[(u64, bool)]) -> Arc<FakeHost> {
        let answers = answers
            .iter()
            .map(|&(at, is_present)| (Duration::from_secs(at), is_present))
            .collect();
        Arc::new(FakeHost {
            answers,
            told: AtomicUsize::new(0),
            clock: Arc::clone(&self.clock),
        })
    }

    /// Setup, with `host` as the desktop's tray host.
    pub(super) fn set_up_on<H: TestHost + 'static>(&self, host: Arc<H>) {
        before_first_appearance(self.app.handle(), Arc::clone(&host) as Arc<dyn TrayHost>);
        *self.host.lock().unwrap_or_else(PoisonError::into_inner) = Some(host as Arc<dyn TestHost>);
    }

    /// Setup on a desktop with a tray host.
    pub(super) fn set_up_with_tray(&self) {
        self.set_up(&[(0, true)]);
    }

    /// Setup on a desktop with no tray host.
    pub(super) fn set_up_without_tray(&self) {
        self.set_up(&[(0, false)]);
    }

    /// When the window would show anyway, if a wait for its page was armed.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.first().deadline()
    }

    /// When the window comes back from the tray, if a wait for a tray host
    /// is on.
    pub(super) fn tray_deadline(&self) -> Option<Instant> {
        self.app.state::<TrayWatch>().deadline()
    }

    /// Runs the start's clock until the tray host has answered all it has,
    /// and no wait is on; the times it moved to. It fails, never hangs, if
    /// a wait goes on past any the start has, or nothing the clock can end
    /// is left to wait for.
    pub(super) fn run_out(&self) -> Vec<Duration> {
        let mut waits = Vec::new();
        let settled = self.clock.run(self.settled(), |wake| {
            assert!(wake < NEVER, "waited for ever: {wake:?}");
            waits.push(wake);
        });
        block_on(settled);
        waits
    }

    /// Once the host has answered all it has, and then once neither the
    /// page's wait nor the tray's is on.
    async fn settled(&self) {
        let host = self.host.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.until(|_| host.as_ref().is_none_or(|host| host.has_told_all()))
            .await;
        let (first, tray) = (self.first(), self.app.state::<TrayWatch>());
        let mut waits = pin!(async {
            first.settled().await;
            tray.settled().await;
        });
        self.until(|context| waits.as_mut().poll(context).is_ready())
            .await;
    }

    /// Polls the condition `is_done` names and ends once it holds, turning
    /// the runtime between polls; it fails if that takes [`STILL_TURNS`]
    /// turns while the clock stands still, so a test never waits for ever.
    async fn until(&self, mut is_done: impl FnMut(&mut Context<'_>) -> bool) {
        loop {
            let at = self.clock.elapsed();
            for _ in 0..STILL_TURNS {
                if poll_fn(|context| Poll::Ready(is_done(context))).await {
                    return;
                }
                tokio::task::yield_now().await;
            }
            assert_ne!(
                self.clock.elapsed(),
                at,
                "stuck: waiting on nothing the clock can end"
            );
        }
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

fn started(app: App<MockRuntime>, activator: Arc<FakeActivator>, clock: Arc<ManualClock>) -> Started {
    let timer: Arc<dyn ClockPort> = Arc::clone(&clock) as _;
    app.manage(TrayWatch::new(Arc::clone(&timer)));
    app.manage(add::Pending::default());
    app.manage(crate::activation::fakes::page_told_closed(&timer));
    app.manage(bitwire_desktop::refusals::Refusals::default());
    Started {
        activator,
        clock,
        app,
        host: Mutex::new(None),
    }
}

/// A start, `--hidden` or not, given `given`.
pub(super) fn start(is_hidden: bool, given: Given) -> Started {
    one_thread();
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = app_on(&activator, &clock);
    app.manage(first_appearance(is_hidden, given, &clock));
    started(app, activator, clock)
}

/// A start, `--hidden` or not, whose windows the app has not created yet,
/// as between building the app and its `Ready`.
pub(super) fn start_before_its_windows(is_hidden: bool) -> Started {
    one_thread();
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    let system: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(&activator) as _;
    let timer: Arc<dyn ClockPort> = Arc::clone(&clock) as _;
    app.manage(Activator::new(system, timer));
    app.manage(first_appearance(is_hidden, Given::None, &clock));
    started(app, activator, clock)
}

pub(super) fn normal() -> Started {
    start(false, Given::None)
}

pub(super) fn hidden() -> Started {
    start(true, Given::None)
}
