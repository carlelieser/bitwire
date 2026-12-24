//! How often each kind of step and each check ran, over every seed.

#[derive(Debug, Default)]
pub struct Coverage {
    pub added: usize,
    pub served: usize,
    pub failed: usize,
    /// Requests answered `429` with `Retry-After`.
    pub busied: usize,
    pub redirected: usize,
    /// Pauses of a job that had no request open: it was waiting in line.
    pub paused_waiting: usize,
    pub resumed: usize,
    pub removed: usize,
    pub restarted: usize,
    pub resized: usize,
    /// Times the global speed limit was set or lifted.
    pub limited: usize,
    /// Steps that let paused time pass.
    pub waited: usize,
    pub lookups: usize,
    pub probes_answered: usize,
    pub probes_busy: usize,
    pub probes_quiet: usize,
    /// Steps that found a host or the engine with every connection taken.
    pub at_a_limit: usize,
    /// Steps a job wanting a connection held none from start to end.
    pub starving: usize,
    /// `job.probe` requests that arrived after another on their host.
    pub in_turn: usize,
}

impl Coverage {
    pub fn absorb(&mut self, other: &Self) {
        for (total, count) in self.counts_mut().into_iter().zip(other.counts()) {
            *total += count;
        }
    }

    /// Every count, in the order the fields are declared.
    pub fn counts(&self) -> [usize; 19] {
        [
            self.added,
            self.served,
            self.failed,
            self.busied,
            self.redirected,
            self.paused_waiting,
            self.resumed,
            self.removed,
            self.restarted,
            self.resized,
            self.limited,
            self.waited,
            self.lookups,
            self.probes_answered,
            self.probes_busy,
            self.probes_quiet,
            self.at_a_limit,
            self.starving,
            self.in_turn,
        ]
    }

    fn counts_mut(&mut self) -> [&mut usize; 19] {
        [
            &mut self.added,
            &mut self.served,
            &mut self.failed,
            &mut self.busied,
            &mut self.redirected,
            &mut self.paused_waiting,
            &mut self.resumed,
            &mut self.removed,
            &mut self.restarted,
            &mut self.resized,
            &mut self.limited,
            &mut self.waited,
            &mut self.lookups,
            &mut self.probes_answered,
            &mut self.probes_busy,
            &mut self.probes_quiet,
            &mut self.at_a_limit,
            &mut self.starving,
            &mut self.in_turn,
        ]
    }
}
