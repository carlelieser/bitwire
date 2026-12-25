//! A start with or without `--hidden` (ARCHITECTURE §10.1), on Tauri's mock
//! runtime with a fake activator, a fake tray host and a manual clock.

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

/// One thread, so a task the clock wakes runs before the clock moves again;
/// set once per process (nextest runs each test in its own).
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

pub(super) fn block_on<F: Future>(work: F) -> F::Output {
    one_thread().block_on(work)
}

/// Further than any wait of a start: the clock moving there means a wait that should not exist.
const NEVER: Duration = Duration::from_secs(3_600);

const STILL_TURNS: usize = 64;

pub(super) trait TestHost: TrayHost {
    fn has_told_all(&self) -> bool;
}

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

    pub(super) fn set_up(&self, answers: &[(u64, bool)]) {
        self.set_up_on(self.host_answering(answers));
    }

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

    pub(super) fn set_up_on<H: TestHost + 'static>(&self, host: Arc<H>) {
        before_first_appearance(self.app.handle(), Arc::clone(&host) as Arc<dyn TrayHost>);
        *self.host.lock().unwrap_or_else(PoisonError::into_inner) = Some(host as Arc<dyn TestHost>);
    }

    pub(super) fn set_up_with_tray(&self) {
        self.set_up(&[(0, true)]);
    }

    pub(super) fn set_up_without_tray(&self) {
        self.set_up(&[(0, false)]);
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.first().deadline()
    }

    pub(super) fn tray_deadline(&self) -> Option<Instant> {
        self.app.state::<TrayWatch>().deadline()
    }

    /// Fails rather than hangs if a wait outlasts any the start has.
    pub(super) fn run_out(&self) -> Vec<Duration> {
        let mut waits = Vec::new();
        let settled = self.clock.run(self.settled(), |wake| {
            assert!(wake < NEVER, "waited for ever: {wake:?}");
            waits.push(wake);
        });
        block_on(settled);
        waits
    }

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

    /// Fails after [`STILL_TURNS`] turns with the clock still, so a test never hangs.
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

pub(super) fn start(is_hidden: bool, given: Given) -> Started {
    one_thread();
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = app_on(&activator, &clock);
    app.manage(first_appearance(is_hidden, given, &clock));
    started(app, activator, clock)
}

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
