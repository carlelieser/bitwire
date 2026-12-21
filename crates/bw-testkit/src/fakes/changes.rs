use tokio::sync::watch;

/// Counts the changes a fake reports, so a test can wait for the next one
/// instead of polling.
#[derive(Debug)]
pub struct Changes(watch::Sender<u64>);

impl Default for Changes {
    fn default() -> Self {
        Self(watch::Sender::new(0))
    }
}

impl Changes {
    pub fn report(&self) {
        self.0.send_modify(|count| *count += 1);
    }

    /// A receiver that sees every change reported after this call.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.0.subscribe()
    }
}
