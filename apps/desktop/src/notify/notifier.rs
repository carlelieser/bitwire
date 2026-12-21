//! The notifications shown and not answered yet: each under an id of its
//! own, until the person activates or closes it, or it is among the oldest.

use std::collections::VecDeque;

use super::content::{Content, Effect, Kind, Notification, Response, Switches};

/// Notifications nobody answers are remembered only so long.
pub const MAX_WAITING: usize = 100;

#[derive(Default)]
pub struct Notifier {
    switches: Switches,
    /// Oldest first.
    waiting: VecDeque<Notification>,
    shown: u64,
    has_complained: bool,
}

impl Notifier {
    pub fn set_switches(&mut self, switches: Switches) {
        self.switches = switches;
    }

    /// The notification to show for `kind`, remembered until it is answered;
    /// none when the person switched that event off.
    pub fn prepare(&mut self, kind: Kind, content: Content) -> Option<Notification> {
        if !self.switches.is_on(kind) {
            return None;
        }
        self.shown += 1;
        let notification = Notification {
            id: format!("bitwire-{}", self.shown),
            content,
        };
        self.waiting.push_back(notification.clone());
        if self.waiting.len() > MAX_WAITING {
            self.waiting.pop_front();
        }
        Some(notification)
    }

    /// What answering notification `id` with `response` does, once; nothing
    /// for a notification closed, forgotten, or never shown.
    pub fn respond(&mut self, id: &str, response: &Response) -> Option<Effect> {
        let at = self
            .waiting
            .iter()
            .position(|notification| notification.id == id)?;
        let answered = self.waiting.remove(at)?;
        answered.content.effect_of(response).cloned()
    }

    /// The system refused to show notification `id`. Whether to say so: only
    /// the first time, since the next one would be refused for the same reason.
    pub fn refused(&mut self, id: &str) -> bool {
        self.waiting.retain(|notification| notification.id != id);
        !std::mem::replace(&mut self.has_complained, true)
    }
}
