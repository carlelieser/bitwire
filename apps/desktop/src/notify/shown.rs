//! The notifications a notification server shows for Bitwire (Linux, on
//! the session bus): the server's id for each, and Bitwire's.

use std::collections::VecDeque;

use super::content::Response;
use super::notifier::MAX_WAITING;

/// What the specification calls activating the notification itself.
pub const DEFAULT_ACTION: &str = "default";

struct Entry {
    server_id: u32,
    id: String,
}

/// Oldest first; as many as the notifier remembers.
#[derive(Default)]
pub struct Shown(VecDeque<Entry>);

impl Shown {
    /// The server showed Bitwire's notification `id` as `server_id`.
    pub fn put(&mut self, server_id: u32, id: String) {
        self.0.push_back(Entry { server_id, id });
        if self.0.len() > MAX_WAITING {
            self.0.pop_front();
        }
    }

    /// Bitwire's id for an answer. An action comes before the close that
    /// follows it; the close forgets the id.
    pub fn bitwire_id(&mut self, server_id: u32, response: &Response) -> Option<String> {
        let at = self.0.iter().position(|entry| entry.server_id == server_id)?;
        if *response == Response::Closed {
            return self.0.remove(at).map(|entry| entry.id);
        }
        self.0.get(at).map(|entry| entry.id.clone())
    }
}

/// What an `ActionInvoked` with `key` answers.
pub fn response_of(key: &str) -> Response {
    if key == DEFAULT_ACTION {
        Response::Default
    } else {
        Response::Action(key.to_owned())
    }
}
