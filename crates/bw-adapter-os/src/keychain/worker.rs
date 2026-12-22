//! The one thread keychain calls run on, one at a time. A call that hangs
//! on the system parks this thread alone; the rest wait their turn without
//! holding a thread of the async runtime or its blocking pool.

use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread;

type Call = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(super) struct Worker {
    calls: Mutex<Option<Sender<Call>>>,
}

impl Worker {
    /// Queues `call`, starting the thread on first use; `false` when the
    /// thread is gone. The thread ends once the worker is dropped and the
    /// calls queued before it have run.
    pub fn queue(&self, call: Call) -> bool {
        let mut calls = self.calls.lock().expect("keychain worker lock");
        let sender = calls.get_or_insert_with(start);
        sender.send(call).is_ok()
    }
}

fn start() -> Sender<Call> {
    let (sender, calls) = channel::<Call>();
    let run = move || {
        for call in calls {
            call();
        }
    };
    // A thread that does not start drops `calls`, so every call fails.
    let _ = thread::Builder::new()
        .name("bitwire-keychain".to_owned())
        .spawn(run);
    sender
}
