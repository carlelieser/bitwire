use super::{Ageing, HOLD, Pending, Reading, TrustedTime, Verdict, Watch};
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Followed {
    reading: Reading,
    completions: u64,
}

impl Followed {
    pub(super) fn completions(self) -> u64 {
        self.completions
    }

    fn is_held_by(self, now: Reading) -> bool {
        now.at >= self.reading.at + HOLD
    }

    fn line_at(self, now: Reading) -> Reading {
        Reading {
            wall: now.wall.min(self.reading.expected(now.at)),
            at: now.at,
        }
    }
}

impl TrustedTime {
    pub(super) fn judge(&mut self, now: Reading, completions: u64) -> Verdict {
        let Some(trusted) = self.trusted.filter(|_| self.has_read) else {
            return self.begin_watch(now, completions);
        };
        if trusted.keeps_pace(now) {
            // Not believed: a clock that gains a little each pass would
            // carry the trusted time ahead without keeping step for an hour.
            self.lower = None;
            self.follow_in_step(now, completions);
            return Verdict::Trusted(self.in_step_time(now));
        }
        self.in_step = None;
        if trusted.drift(now) < 0 {
            // Behind: aging by the earlier time removes less. The belief
            // stays, so a clock that comes back to it is believed at once.
            self.follow_down(now, completions);
            return Verdict::Trusted(now.wall);
        }
        self.begin_watch(now, completions)
    }

    /// A start behind the last run earns no running time while the clock keeps pace, so an error
    /// begun there is never excused.
    fn begin_watch(&mut self, now: Reading, completions: u64) -> Verdict {
        let pending = if self.is_behind_start(now) {
            Pending::begin_behind(now, completions)
        } else {
            Pending::begin(now, completions)
        };
        self.pending = Some(pending);
        self.in_step = None;
        self.lower = None;
        self.watch(pending, now, completions)
    }

    /// A start can be checked only for not being behind the last run, so a later start that read
    /// ahead must not inherit the time watched before it.
    pub(super) fn watch(&mut self, pending: Pending, now: Reading, completions: u64) -> Verdict {
        let watched = pending.watched(now.at);
        if watched >= HOLD {
            let has_held = self.has_held;
            self.hold(pending.believed(now.at), now, pending.completions());
            if pending.is_resumed() {
                // It believes a time behind the real one by the time the
                // engine was off, which a clock that stood still meanwhile
                // keeps pace with.
                self.has_held = has_held;
            }
            return self.judge(now, completions);
        }
        Verdict::Pending(Watch {
            lower: self.lower_bound(now.at),
            reading: now.wall,
            remaining: HOLD - watched,
        })
    }

    /// A belief behind the highest beyond the slack, as from a stale clock at boot, owes nothing: a
    /// job it would owe may have completed long after.
    fn hold(&mut self, belief: Reading, now: Reading, through: u64) {
        let is_behind = self.is_behind_highest(belief.wall);
        if !is_behind {
            self.owe(belief.wall, through);
        }
        self.has_held |= !is_behind && belief.keeps_pace(now);
        self.believe(belief);
    }

    fn owe(&mut self, time: Timestamp, through: u64) {
        let at = self.highest.map_or(time, |highest| highest.max(time));
        self.owed = Some(match self.owed {
            Some(owed) => Ageing {
                at: owed.at.max(at),
                through: owed.through.max(through),
            },
            None => Ageing { at, through },
        });
    }

    fn believe(&mut self, now: Reading) {
        self.trusted = Some(now);
        self.pending = None;
        self.lower = None;
    }

    fn in_step_time(&self, now: Reading) -> Timestamp {
        self.trusted
            .map_or(now.wall, |trusted| now.wall.min(trusted.expected(now.at)))
    }

    /// Never believes more than the reading now, so a hold gains the trusted time at most the
    /// slack.
    fn follow_in_step(&mut self, now: Reading, completions: u64) {
        let from = Followed {
            reading: now,
            completions,
        };
        match self.in_step {
            Some(followed) if followed.reading.keeps_pace(now) => {
                if followed.is_held_by(now) {
                    self.hold(followed.line_at(now), now, followed.completions);
                    self.in_step = Some(from);
                }
            }
            _ => self.in_step = Some(from),
        }
    }

    /// Held once it keeps pace: it was put right, not glitched.
    fn follow_down(&mut self, now: Reading, completions: u64) {
        match self.lower {
            Some(lower) if lower.reading.keeps_pace(now) => {
                if lower.is_held_by(now) {
                    self.hold(now, now, lower.completions);
                }
            }
            _ => {
                self.lower = Some(Followed {
                    reading: now,
                    completions,
                });
            }
        }
    }
}
