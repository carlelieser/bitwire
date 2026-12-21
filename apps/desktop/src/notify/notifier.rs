//! The notifications shown and not answered yet: each under an id of its
//! own, until the person activates or closes it, or it is among the oldest.
//! Until a window tells the person's switches, those due wait for them.

use std::collections::VecDeque;

use super::content::{Content, Effect, Kind, Notification, Response, Switches};

/// Notifications nobody answers are remembered only so long.
pub const MAX_WAITING: usize = 100;

#[derive(Default)]
pub struct Notifier {
    /// `None` until a window applied the client settings.
    switches: Option<Switches>,
    /// What came before the switches did, oldest first.
    held: VecDeque<(Kind, Content)>,
    /// Oldest first.
    waiting: VecDeque<Notification>,
    shown: u64,
    has_complained: bool,
}

impl Notifier {
    /// The person's switches; what waited for them and is switched on is to be shown now.
    pub fn set_switches(&mut self, switches: Switches) -> Vec<Notification> {
        self.switches = Some(switches);
        let held = std::mem::take(&mut self.held);
        held.into_iter()
            .filter_map(|(kind, content)| self.prepare(kind, content))
            .collect()
    }

    /// The notification to show for `kind`, remembered until it is answered;
    /// none when the person switched that event off, or while their switches are not known.
    pub fn prepare(&mut self, kind: Kind, content: Content) -> Option<Notification> {
        let Some(switches) = self.switches else {
            self.held.push_back((kind, content));
            if self.held.len() > MAX_WAITING {
                self.held.pop_front();
            }
            return None;
        };
        if !switches.is_on(kind) {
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
