//! After every moment the engine acts at: the reading it took in, if
//! any, and what the history lost, against the oracle.

use std::collections::HashMap;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_core::retention::Retention;

use super::Removal;
use super::allowance::Stamp;
use super::bar::{Reading, SLACK};
use super::coverage::During;
use super::machine::{Machine, Tracked};
use crate::support::history::{DAY, EVERY};
use crate::support::idle;

/// What the engine did at the moment a settle follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Its timers fired, or it stopped: what it read feeds its belief.
    Timer,
    /// A pass surely ran: a start, or a change of the policy.
    Pass,
    /// A person acted: a download, an Undo, or a count. What it read
    /// there feeds no belief, so only the bar takes it in.
    Act,
}

impl Machine {
    /// Lets the engine do all it does now, takes in every reading it
    /// took, and checks what it removed. Says how many jobs it removed.
    pub async fn settle(&mut self, moment: Moment) -> Result<usize, String> {
        self.quiet().await?;
        let highest = self.highest.floor();
        let readings = self.history().readings();
        if readings > self.readings {
            let reading = self.reading_now();
            self.take(reading, moment);
        }
        self.readings = readings;
        let removed = self.removed(highest).await?;
        if let Retention::Days(_) = self.policy {
            let during = During {
                gain: self.wall.gain(),
                is_settled: self.settled.is_settled(),
                is_set_right: self.is_set_right(),
            };
            self.tally.removed_by_days(&removed, during);
        }
        let at = self.history().clock.elapsed();
        let is_passed = self.tally.is_passed(at, moment == Moment::Pass);
        self.check_removed(&removed, is_passed)?;
        self.check_live()?;
        self.check_settled()?;
        Ok(removed.len())
    }

    /// Waits until every timer due by now has fired and its task waits again.
    async fn quiet(&self) -> Result<(), String> {
        let clock = &self.history().clock;
        for _ in 0..8 {
            idle().await;
            let now = clock.elapsed();
            if clock.sleepers().iter().all(|sleeper| sleeper.due > now) {
                return Ok(());
            }
        }
        Err("the engine's timers did not settle".to_owned())
    }

    /// Whether a wall clock ahead kept step for an hour, and the last
    /// reading is right.
    fn is_set_right(&self) -> bool {
        let is_held_ahead = self.bar.held().iter().any(|held| held.error > SLACK);
        let is_right = self.bar.last().is_some_and(|last| last.error().abs() <= SLACK);
        is_held_ahead && is_right
    }

    fn take(&mut self, reading: Reading, moment: Moment) {
        self.bar.take(reading);
        self.highest.take(reading, moment != Moment::Act);
        self.settled.take(reading, self.bar.is_last_excluded());
        self.tally.read(reading, moment == Moment::Act);
        self.tally.reached(&self.bar, &self.jobs);
        if moment == Moment::Act {
            return;
        }
        let place = self.place;
        self.live.iter_mut().for_each(|live| live.take(reading, place));
        self.last = Some(reading);
    }

    /// The tracked jobs the history no longer lists, taken off the
    /// tracking; notes the true time each kept job's ageing start is
    /// first seen written at, and checks it against `highest`, a time the
    /// engine surely believed before this moment.
    async fn removed(&mut self, highest: Option<i64>) -> Result<Vec<Tracked>, String> {
        let jobs = self.history().fixture.state.jobs(None).await.expect("jobs");
        let listed: HashMap<JobId, Option<i64>> = jobs
            .iter()
            .filter(|job| job.state == State::Complete)
            .map(|job| (job.id, job.ages_from.map(|at| at.0)))
            .collect();
        let (kept, removed): (Vec<Tracked>, _) =
            self.jobs.iter().partition(|job| listed.contains_key(&job.id));
        let now = self.truth();
        self.jobs = kept;
        for job in self.jobs.iter_mut().filter(|job| job.stamped.is_none()) {
            if let Some(ages_from) = listed[&job.id] {
                check_highest(job.place, ages_from, highest)?;
                job.stamped = Some(Stamp {
                    seen_at: now,
                    ages_from,
                });
                self.tally.stamped(job, now);
            }
        }
        for job in &removed {
            self.live.iter_mut().for_each(|live| live.removed(job.place));
            self.removals.push(Removal {
                place: job.place,
                origin: job.origin,
                at: now,
            });
        }
        Ok(removed)
    }

    fn check_removed(&self, removed: &[Tracked], is_pass: bool) -> Result<(), String> {
        match self.policy {
            Retention::Forever => removed
                .first()
                .map_or(Ok(()), |job| Err(format!("forever removed {}", job.id))),
            Retention::Days(days) => removed.iter().try_for_each(|job| self.check_age(job, days)),
            Retention::Items(items) => self.check_items(removed, items, is_pass),
        }
    }

    /// The bar: no job goes earlier than its days by the true time, less
    /// what the oracle allows it for the clocks that kept step for an hour.
    fn check_age(&self, job: &Tracked, days: u32) -> Result<(), String> {
        let now = self.truth();
        let early = i64::from(days) * DAY - (now - job.origin);
        let allowance = self.bar.allowance(job.origin, job.stamped, now);
        if early <= allowance.total() {
            return Ok(());
        }
        Err(format!(
            "job at place {} removed {early}s before it was due by the true time; the oracle allows it {}s (ahead {}, behind {})",
            job.place,
            allowance.total(),
            allowance.ahead,
            allowance.behind
        ))
    }

    /// Items: the pass keeps the newest by the completion order, so a
    /// removal, and every pass that must have run since the last change,
    /// leaves exactly that many, all newer than any it removed.
    fn check_items(&self, removed: &[Tracked], items: u32, is_pass: bool) -> Result<(), String> {
        let items = usize::try_from(items).expect("a count");
        let kept = self.jobs.len();
        let is_removal = !removed.is_empty();
        if (is_removal || is_pass) && kept != items.min(kept + removed.len()) {
            return Err(format!("{items} items kept {kept}, removing {}", removed.len()));
        }
        let oldest_kept = self.jobs.iter().map(|job| job.place).min();
        let newest_removed = removed.iter().map(|job| job.place).max();
        match (oldest_kept, newest_removed) {
            (Some(kept), Some(removed)) if removed > kept => Err(format!(
                "items removed place {removed} and kept older place {kept}"
            )),
            _ => Ok(()),
        }
    }

    /// Liveness: a job due by the ordinary schedule goes at the pass
    /// after, the next start's included.
    fn check_live(&mut self) -> Result<(), String> {
        let (Some(live), Retention::Days(days), Some(last)) = (self.live.as_ref(), self.policy, self.last)
        else {
            return Ok(());
        };
        let span = i64::from(days) * DAY;
        let now = self.history().clock.elapsed();
        let ages_by = live.ages_by(last.at);
        let due: Vec<u64> = self
            .jobs
            .iter()
            .filter(|job| {
                live.starts(job.place)
                    .zip(ages_by)
                    .is_some_and(|(starts, at)| at >= starts + span)
            })
            .map(|job| job.place)
            .collect();
        self.due.retain(|(place, _, _)| due.contains(place));
        for place in due {
            match self.due.iter().find(|(due, _, _)| *due == place) {
                Some((_, run, at)) if *run != self.run || now >= *at + EVERY + Duration::from_secs(1) => {
                    return Err(format!(
                        "job at place {place} was due by the schedule and was not removed"
                    ));
                }
                Some(_) => {}
                None => self.due.push((place, self.run, now)),
            }
        }
        Ok(())
    }
}

impl Machine {
    /// Lateness once the clock is right again: no job is listed past the
    /// deadline `Settled` gives it in this run.
    fn check_settled(&self) -> Result<(), String> {
        let Retention::Days(days) = self.policy else {
            return Ok(());
        };
        let now = self.truth();
        let errors = self.bar.held().into_iter().map(|held| held.error);
        let ahead = errors.max().unwrap_or(0).max(0);
        let late = self.jobs.iter().find(|job| {
            self.settled
                .deadline(job.origin, days, ahead)
                .is_some_and(|deadline| now >= deadline)
        });
        late.map_or(Ok(()), |job| {
            Err(format!(
                "job at place {} listed from {} is still listed at {now}, past its deadline once the clock was right again",
                job.place, job.origin
            ))
        })
    }
}

/// The body's limit (F-3.4): no job starts to age before the highest time
/// the engine believed, so a clock behind, believed for a while and then
/// set right, never makes the jobs that completed meanwhile look old.
fn check_highest(place: u64, ages_from: i64, highest: Option<i64>) -> Result<(), String> {
    match highest {
        Some(highest) if ages_from < highest - SLACK => Err(format!(
            "job at place {place} ages from {ages_from}, before {highest}, a time the engine believed"
        )),
        _ => Ok(()),
    }
}
