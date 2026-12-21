//! The notifications shown and not answered yet: each under an id of its
//! own, until the person activates or closes it, it is among the oldest, or
//! it can no longer be answered. Until a window tells the person's
//! switches, those due wait for them.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

use super::content::{Content, Effect, Kind, Notification, Response, Switches};
use super::ids;

/// Notifications nobody answers are remembered only so many.
pub const MAX_WAITING: usize = 100;
/// How long a notification can be answered; the system is asked to remove it then.
pub const ANSWERABLE: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Notifier {
    clock: Arc<dyn ClockPort>,
    /// `None` until a window applied the client settings.
    switches: Option<Switches>,
    /// What came before the switches did, oldest first.
    held: VecDeque<(Kind, Content)>,
    /// Oldest first, each with when it was shown.
    waiting: VecDeque<(Notification, Instant)>,
    has_complained: bool,
}

impl Notifier {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            clock,
            switches: None,
            held: VecDeque::new(),
            waiting: VecDeque::new(),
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
            content,
        };
        self.waiting.push_back((notification.clone(), self.clock.now()));
        if self.waiting.len() > MAX_WAITING {
            self.waiting.pop_front();
        }
        Ok(Some(notification))
    }

    /// What answering notification `id` with `response` does, once; nothing
    /// for a notification closed, forgotten, or never shown.
    pub fn respond(&mut self, id: &str, response: &Response) -> Option<Effect> {
        self.forget_expired();
        let at = self
            .waiting
            .iter()
            .position(|(notification, _)| notification.id == id)?;
        let (answered, _) = self.waiting.remove(at)?;
        answered.content.effect_of(response).cloned()
    }

    /// The system refused to show notification `id`, or one could not be
    /// made. Whether to say so: only the first time, since the next one would
    /// be refused for the same reason.
    pub fn refused(&mut self, id: Option<&str>) -> bool {
        self.waiting.retain(|(notification, _)| Some(notification.id.as_str()) != id);
        !std::mem::replace(&mut self.has_complained, true)
    }

    fn forget_expired(&mut self) {
        let now = self.clock.now();
        self.waiting
            .retain(|(_, shown_at)| now.duration_since(*shown_at) < ANSWERABLE);
    }
}
