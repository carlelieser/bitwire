//! Maps a notification server's ids to Bitwire's (Linux). Only the connection
//! that showed a notification may answer it, since any program on the bus can
//! send a signal that looks like one.

use std::collections::VecDeque;

use super::content::Response;
use super::notifier::MAX_WAITING;

pub const DEFAULT_ACTION: &str = "default";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub server_id: u32,
    /// The unique bus name of the connection that sent it.
    pub sender: String,
    pub response: Response,
}

struct Entry {
    server_id: u32,
    server: String,
    id: String,
}

#[derive(Default)]
pub struct Shown(VecDeque<Entry>);

impl Shown {
    pub fn put(&mut self, server_id: u32, server: String, id: String) {
        self.0.push_back(Entry {
            server_id,
            server,
            id,
        });
        if self.0.len() > MAX_WAITING {
            self.0.pop_front();
        }
    }

    /// An action comes before the close that follows it; the close forgets the id.
    pub fn bitwire_id(&mut self, heard: &Heard) -> Option<String> {
        let at = self
            .0
            .iter()
            .position(|entry| entry.server_id == heard.server_id && entry.server == heard.sender)?;
        if heard.response == Response::Closed {
            return self.0.remove(at).map(|entry| entry.id);
        }
        self.0.get(at).map(|entry| entry.id.clone())
    }
}

impl Shown {
    pub fn take_all(&mut self) -> Vec<(u32, String)> {
        self.0
            .drain(..)
            .map(|entry| (entry.server_id, entry.server))
            .collect()
    }
}

pub fn response_of(key: &str) -> Response {
    if key == DEFAULT_ACTION {
        Response::Default
    } else {
        Response::Action(key.to_owned())
    }
}
