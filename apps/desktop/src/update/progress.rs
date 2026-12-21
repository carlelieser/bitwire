//! How far a download has come, told once per whole percent: a window needs
//! no more, and a package may arrive in thousands of chunks.

/// Bytes received so far, and the package's size when the server said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub received: u64,
    pub total: Option<u64>,
}

#[derive(Default)]
pub struct Meter {
    received: u64,
    told: Option<u64>,
}

impl Meter {
    /// Takes in a chunk; returns the progress when its percentage is a new
    /// one. Without a known size there is no percentage, so nothing to tell.
    pub fn add(&mut self, chunk: usize, total: Option<u64>) -> Option<Progress> {
        self.received += chunk as u64;
        let total = total.filter(|total| *total > 0)?;
        let percent = (self.received * 100 / total).min(100);
        if self.told == Some(percent) {
            return None;
        }
        self.told = Some(percent);
        Some(Progress {
            received: self.received.min(total),
            total: Some(total),
        })
    }
}
