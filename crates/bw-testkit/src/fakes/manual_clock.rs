use std::collections::BTreeMap;
use std::future::poll_fn;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sleeper {
    pub started: Duration,
    pub due: Duration,
}

/// Virtual time that moves only when the test calls [`ManualClock::advance`]
/// or [`ManualClock::advance_to`], so the test picks the exact moment each
/// timer fires.
#[derive(Debug)]
pub struct ManualClock {
    start: Instant,
    start_wall: Timestamp,
    inner: Mutex<Inner>,
    sleepers: watch::Sender<Vec<Sleeper>>,
}

#[derive(Debug, Default)]
struct Inner {
    elapsed: Duration,
    /// Time the machine spent asleep, which monotonic time leaves out.
    asleep: Duration,
    wall_skew: i64,
    next_id: u64,
    pending: BTreeMap<u64, Pending>,
}

#[derive(Debug)]
struct Pending {
    sleeper: Sleeper,
    waker: Option<Waker>,
}

impl ManualClock {
    pub fn new(start_wall: Timestamp) -> Self {
        Self {
            start: Instant::now(),
            start_wall,
            inner: Mutex::default(),
            sleepers: watch::Sender::new(Vec::new()),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.lock().elapsed
    }

    pub fn advance(&self, duration: Duration) {
        self.advance_to(self.elapsed() + duration);
    }

    /// Time never moves back.
    pub fn advance_to(&self, elapsed: Duration) {
        let wakers: Vec<Waker> = {
            let mut inner = self.lock();
            assert!(elapsed >= inner.elapsed, "a clock never moves back");
            inner.elapsed = elapsed;
            inner
                .pending
                .values_mut()
                .filter(|pending| pending.sleeper.due <= elapsed)
                .filter_map(|pending| pending.waker.take())
                .collect()
        };
        wakers.into_iter().for_each(Waker::wake);
    }

    /// Monotonic time does not move while the machine sleeps, and no sleep
    /// wakes.
    pub fn suspend(&self, duration: Duration) {
        self.lock().asleep += duration;
    }

    /// Negative is behind.
    pub fn set_wall_skew(&self, seconds: i64) {
        self.lock().wall_skew = seconds;
    }

    pub fn sleepers(&self) -> Vec<Sleeper> {
        self.sleepers.borrow().clone()
    }

    pub fn watch_sleepers(&self) -> watch::Receiver<Vec<Sleeper>> {
        self.sleepers.subscribe()
    }

    pub async fn sleeping(&self, predicate: impl Fn(&Sleeper) -> bool) -> Sleeper {
        let mut sleepers = self.sleepers.subscribe();
        let pending = sleepers
            .wait_for(|sleepers| sleepers.iter().any(&predicate))
            .await
            .expect("the clock outlives its subscribers");
        *pending
            .iter()
            .find(|sleeper| predicate(sleeper))
            .expect("just matched")
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("clock lock")
    }

    fn register(&self, duration: Duration) -> u64 {
        let id = {
            let mut inner = self.lock();
            let (id, started) = (inner.next_id, inner.elapsed);
            inner.next_id += 1;
            let sleeper = Sleeper {
                started,
                due: started + duration,
            };
            inner.pending.insert(id, Pending { sleeper, waker: None });
            id
        };
        self.publish();
        id
    }

    fn poll_due(&self, id: u64, context: &Context<'_>) -> Poll<()> {
        let mut inner = self.lock();
        let elapsed = inner.elapsed;
        let pending = inner.pending.get_mut(&id).expect("registered until dropped");
        if pending.sleeper.due <= elapsed {
            return Poll::Ready(());
        }
        pending.waker = Some(context.waker().clone());
        Poll::Pending
    }

    fn unregister(&self, id: u64) {
        self.lock().pending.remove(&id);
        self.publish();
    }

    fn publish(&self) {
        let sleepers = self
            .lock()
            .pending
            .values()
            .map(|pending| pending.sleeper)
            .collect();
        self.sleepers.send_replace(sleepers);
    }
}

struct Registered<'a> {
    clock: &'a ManualClock,
    id: u64,
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        self.clock.unregister(self.id);
    }
}

#[async_trait]
impl ClockPort for ManualClock {
    fn now(&self) -> Instant {
        self.start + self.elapsed()
    }

    fn wall(&self) -> Timestamp {
        let skew = self.lock().wall_skew;
        let seconds = i64::try_from(self.since_boot().as_secs()).unwrap_or(i64::MAX);
        Timestamp(self.start_wall.0.saturating_add(seconds).saturating_add(skew))
    }

    fn since_boot(&self) -> Duration {
        let inner = self.lock();
        inner.elapsed + inner.asleep
    }

    async fn sleep(&self, duration: Duration) {
        let registered = Registered {
            clock: self,
            id: self.register(duration),
        };
        poll_fn(|context| self.poll_due(registered.id, context)).await;
    }
}
