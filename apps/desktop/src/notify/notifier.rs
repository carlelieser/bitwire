//! The notifications shown and not answered yet. An answer is acted on once,
//! though Windows tells it twice for a toast on the screen.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

use super::content::{Answer, Content, Effect, Kind, Notification, Response, Switches};
use super::ids;

pub const MAX_WAITING: usize = 100;
pub const ANSWERABLE: Duration = Duration::from_secs(24 * 60 * 60);
pub const AT_QUIT: Duration = Duration::from_secs(2);

pub struct Notifier {
    clock: Arc<dyn ClockPort>,
    /// `None` until a window applied the client settings.
    switches: Option<Switches>,
    /// What came before the switches did.
    held: VecDeque<(Kind, Content)>,
    waiting: VecDeque<(Notification, Instant)>,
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

    pub fn set_switches(&mut self, switches: Switches) -> Vec<Result<Notification, String>> {
        self.switches = Some(switches);
        let held = std::mem::take(&mut self.held);
        held.into_iter()
            .filter_map(|(kind, content)| self.prepare(kind, content).transpose())
            .collect()
    }

    /// None when the event is switched off, or held while the switches are not known.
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

    /// A notification this run never showed does what its activation carries, if anything.
    pub fn respond(&mut self, answer: &Answer) -> Option<(Effect, crate::activation::Given)> {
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
                .filter(|_| answer.response != Response::Closed)
                .map(|effect| (effect, answer.given.clone()));
        };
        let (answered, _) = self.waiting.remove(at)?;
        answered
            .content
            .effect_of(&answer.response)
            .cloned()
            .map(|effect| (effect, answer.given.clone()))
    }

    pub fn unanswered(&self) -> Vec<String> {
        self.waiting
            .iter()
            .map(|(notification, _)| notification.id.clone())
            .collect()
    }

    /// Says so only the first time, since the next would be refused for the same reason.
    pub fn refused(&mut self, id: Option<&str>) -> bool {
        self.waiting
            .retain(|(notification, _)| Some(notification.id.as_str()) != id);
        !std::mem::replace(&mut self.has_complained, true)
    }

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
