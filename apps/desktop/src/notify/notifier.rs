//! The notifications shown and not answered yet: each under an id of its
//! own, until the person activates or closes it, it is among the oldest, or
//! it can no longer be answered. Until a window tells the person's
//! switches, those due wait for them. An answer is acted on once, though
//! Windows tells it twice for a toast on the screen.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

use super::content::{Answer, Content, Effect, Kind, Notification, Response, Switches};
use super::ids;

/// Notifications nobody answers are remembered only so many.
pub const MAX_WAITING: usize = 100;
/// How long a notification can be answered; the system is asked to remove it then.
pub const ANSWERABLE: Duration = Duration::from_secs(24 * 60 * 60);
/// How long quitting waits for each answer of the system that removes notifications.
pub const AT_QUIT: Duration = Duration::from_secs(2);

pub struct Notifier {
    clock: Arc<dyn ClockPort>,
    /// `None` until a window applied the client settings.
    switches: Option<Switches>,
    /// What came before the switches did, oldest first.
    held: VecDeque<(Kind, Content)>,
    /// Oldest first, each with when it was shown.
    waiting: VecDeque<(Notification, Instant)>,
    /// The ids answered in this run, the latest last.
    answered: VecDeque<String>,
    has_complained: bool,
}

impl Notifier {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            clock,
            switches: None,
            held: VecDeque::new(),
            waiting: VecDeque::new(),
            answered: VecDeque::new(),
            has_complained: false,
        }
    }

    /// The person's switches; what waited for them and is switched on is to be shown now.
    pub fn set_switches(&mut self, switches: Switches) -> Vec<Result<Notification, String>> {
        self.switches = Some(switches);
        let held = std::mem::take(&mut self.held);
        held.into_iter()
            .filter_map(|(kind, content)| self.prepare(kind, content).transpose())
            .collect()
    }

    /// The notification to show for `kind`, remembered until it is answered;
    /// none when the person switched that event off, or while their switches
    /// are not known. Fails only when no id can be made for it.
    pub fn prepare(&mut self, kind: Kind, content: Content) -> Result<Option<Notification>, String> {
        let Some(switches) = self.switches else {
            self.held.push_back((kind, content));
            if self.held.len() > MAX_WAITING {
                self.held.pop_front();
            }
            return Ok(None);
        };
        if !switches.is_on(kind) {
            return Ok(None);
        }
        self.forget_expired();
        let notification = Notification {
            id: ids::fresh()?,
            kind,
            content,
        };
        self.waiting.push_back((notification.clone(), self.clock.now()));
        if self.waiting.len() > MAX_WAITING {
            self.waiting.pop_front();
        }
        Ok(Some(notification))
    }

    /// What `answer` does, once. A notification this run showed does what
    /// it was shown with; one it never showed, as an earlier run's, does what
    /// its activation carries, if anything. Nothing for one that was closed
    /// or forgotten.
    pub fn respond(&mut self, answer: &Answer) -> Option<Effect> {
        self.forget_expired();
        if self.answered.contains(&answer.id) {
            return None;
        }
        let shown = self
            .waiting
            .iter()
            .position(|(notification, _)| notification.id == answer.id);
        self.answered.push_back(answer.id.clone());
        if self.answered.len() > MAX_WAITING {
            self.answered.pop_front();
        }
        let Some(at) = shown else {
            return answer
                .carried
                .clone()
                .filter(|_| answer.response != Response::Closed);
        };
        let (answered, _) = self.waiting.remove(at)?;
        answered.content.effect_of(&answer.response).cloned()
    }

    /// The notifications shown and not answered yet, oldest first.
    pub fn unanswered(&self) -> Vec<String> {
        self.waiting
            .iter()
            .map(|(notification, _)| notification.id.clone())
            .collect()
    }

    /// The system refused to show notification `id`, or one could not be
    /// made. Whether to say so: only the first time, since the next one would
    /// be refused for the same reason.
    pub fn refused(&mut self, id: Option<&str>) -> bool {
        self.waiting
            .retain(|(notification, _)| Some(notification.id.as_str()) != id);
        !std::mem::replace(&mut self.has_complained, true)
    }

    /// The words of notification `id` when the system refused it and the
    /// person must hear of it anyway; none for any other.
    pub fn unreached(&self, id: &str) -> Option<String> {
        self.waiting
            .iter()
            .find(|(notification, _)| notification.id == id && notification.kind.must_reach())
            .map(|(notification, _)| notification.content.title.clone())
    }

    fn forget_expired(&mut self) {
        let now = self.clock.now();
        self.waiting
            .retain(|(_, shown_at)| now.duration_since(*shown_at) < ANSWERABLE);
    }
}
