#[derive(Debug, Default)]
pub struct Coverage {
    pub added: usize,
    pub served: usize,
    pub failed: usize,
    pub busied: usize,
    pub redirected: usize,
    pub paused_waiting: usize,
    pub resumed: usize,
    pub removed: usize,
    pub restarted: usize,
    pub resized: usize,
    pub limited: usize,
    pub waited: usize,
    pub lookups: usize,
    pub probes_answered: usize,
    pub probes_busy: usize,
    pub probes_quiet: usize,
    pub at_a_limit: usize,
    pub starving: usize,
    pub in_turn: usize,
}

impl Coverage {
    pub fn absorb(&mut self, other: &Self) {
        for (total, count) in self.counts_mut().into_iter().zip(other.counts()) {
            *total += count;
        }
    }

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
