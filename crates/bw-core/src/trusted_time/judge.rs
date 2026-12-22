//! How the belief takes in one reading, row by row of the table in the
//! module doc.

use super::{HOLD, Pending, Reading, TrustedTime, Verdict, Watch};

impl TrustedTime {
    /// A reading with no watch under way: believed in step, followed down
    /// behind, and watched ahead or when nothing is known.
    pub(super) fn judge(&mut self, now: Reading) -> Verdict {
        let Some(trusted) = self.trusted else {
            return self.begin_watch(now);
        };
        if trusted.keeps_pace(now) {
            self.has_been_in_step = true;
            self.believe(now);
            return Verdict::Trusted(now.wall);
        }
        if trusted.drift(now) < 0 {
            // Behind: aging by the earlier time removes less. The belief
            // stays, so a clock that comes back to it is believed at once.
            self.follow_down(now);
            return Verdict::Trusted(now.wall);
        }
        self.begin_watch(now)
    }

    fn begin_watch(&mut self, now: Reading) -> Verdict {
        let pending = Pending::begin(now);
        self.pending = Some(pending);
        self.watch(pending, now)
    }

    /// Once the watched reading has kept pace for [`HOLD`], believes it
    /// plus the running time watched, never the wall clock now: a start
    /// can be checked only for not being behind the last run, so a later
    /// start that read ahead must not inherit the time watched before it.
    /// The reading now is then taken as against that belief.
    pub(super) fn watch(&mut self, pending: Pending, now: Reading) -> Verdict {
        let watched = pending.watched(now.at);
        if watched >= HOLD {
            self.believe(pending.believed(now.at));
            return self.judge(now);
        }
        Verdict::Pending(Watch {
            lower: self.lower_bound(now.at),
            reading: now.wall,
            remaining: HOLD - watched,
        })
    }

    fn believe(&mut self, now: Reading) {
        self.trusted = Some(now);
        self.pending = None;
        self.lower = None;
    }

    /// Watches a wall clock behind the trusted time, and believes it once
    /// it has kept pace for [`HOLD`]: it was put right, not glitched.
    fn follow_down(&mut self, now: Reading) {
        match self.lower {
            Some(lower) if lower.keeps_pace(now) => {
                if now.at >= lower.at + HOLD {
                    self.believe(now);
                }
            }
            _ => self.lower = Some(now),
        }
    }
}
