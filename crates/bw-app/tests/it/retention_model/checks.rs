//! After every moment the engine acts at: the reading it took in, if
//! any, and what the history lost, against the oracle.

use std::collections::HashSet;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_core::retention::Retention;

use super::bar::Reading;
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
        let readings = self.history().readings();
        if readings > self.readings {
            let reading = self.reading_now();
            self.take(reading, moment);
        }
        self.readings = readings;
        let removed = self.removed().await;
        self.check_removed(&removed, moment == Moment::Pass)?;
        self.check_live()?;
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

    fn take(&mut self, reading: Reading, moment: Moment) {
        self.bar.take(reading);
        if moment == Moment::Act {
            return;
        }
        let place = self.place;
        self.live.iter_mut().for_each(|live| live.take(reading, place));
        self.last = Some(reading);
    }

    /// The tracked jobs the history no longer lists, taken off the tracking.
    async fn removed(&mut self) -> Vec<Tracked> {
        let jobs = self.history().fixture.state.jobs(None).await.expect("jobs");
        let listed: HashSet<JobId> = jobs
            .iter()
            .filter(|job| job.state == State::Complete)
            .map(|job| job.id)
            .collect();
        let (kept, removed) = self.jobs.iter().partition(|job| listed.contains(&job.id));
        self.jobs = kept;
        for job in &removed {
            self.live.iter_mut().for_each(|live| live.removed(job.place));
        }
        removed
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
    /// what the oracle allows for the clocks that kept step for an hour.
    fn check_age(&self, job: &Tracked, days: u32) -> Result<(), String> {
        let age = self.truth() - job.origin;
        let early = i64::from(days) * DAY - age;
        let allowed = self.bar.allowance();
        if early <= allowed {
            return Ok(());
        }
        Err(format!(
            "job at place {} removed {early}s before it was due by the true time; the oracle allows {allowed}s (ahead {}, behind {}, exception {})",
            job.place, self.bar.ahead, self.bar.behind, self.bar.is_excepted
        ))
    }

    /// Items: the pass keeps the newest by the completion order, so a
    /// removal leaves exactly that many, all newer than any it removed.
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
