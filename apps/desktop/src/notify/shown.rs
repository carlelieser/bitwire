//! Maps a notification server's ids to Bitwire's (Linux). Only the connection
//! that showed a notification may answer it, since any program on the bus can
//! send a signal that looks like one.

use std::collections::{HashMap, VecDeque};

use super::content::Response;
use super::notifier::MAX_WAITING;
use crate::activation::Given;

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
pub struct Shown {
    entries: VecDeque<Entry>,
    /// Activation tokens delivered before the action they belong to.
    tokens: HashMap<(u32, String), Given>,
}

impl Shown {
    pub fn put(&mut self, server_id: u32, server: String, id: String) {
        self.entries.push_back(Entry {
            server_id,
            server,
            id,
        });
        if self.entries.len() > MAX_WAITING {
            self.entries.pop_front();
        }
    }

    pub fn remember_token(&mut self, server_id: u32, sender: String, given: Given) {
        if self
            .entries
            .iter()
            .any(|entry| entry.server_id == server_id && entry.server == sender)
        {
            self.tokens.insert((server_id, sender), given);
        }
    }

    pub fn take_token(&mut self, server_id: u32, sender: &str) -> Given {
        self.tokens
            .remove(&(server_id, sender.to_owned()))
            .unwrap_or(Given::None)
    }

    /// An action comes before the close that follows it; the close forgets the id.
    pub fn bitwire_id(&mut self, heard: &Heard) -> Option<String> {
        let at = self
            .entries
            .iter()
            .position(|entry| entry.server_id == heard.server_id && entry.server == heard.sender)?;
        if heard.response == Response::Closed {
            return self.entries.remove(at).map(|entry| entry.id);
        }
        self.entries.get(at).map(|entry| entry.id.clone())
    }
}

impl Shown {
    pub fn take_all(&mut self) -> Vec<(u32, String)> {
        self.entries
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
