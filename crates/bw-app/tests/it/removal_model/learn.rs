//! Reading the ledger in order: each entry updates what the model knows,
//! and each reply is checked against it as it comes.

use super::det::HashSet;
use std::time::Duration;

use bw_app::{Data, Group};
use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::ports::DomainEvent;

use super::calls::{Calls, Kind};
use super::ledger::{Entry, Noted};
use super::oracle::{Open, Oracle, Removing, Restoring};
use super::spec;
use super::taken::Outcome;
use super::{on_disk, on_removed, on_restored, on_tx};

impl Oracle {
    /// Learns from `entries`, the ledger since the last read.
    pub fn learn(&mut self, entries: &[Noted], calls: &mut Calls) -> Result<(), String> {
        for noted in entries {
            self.learn_one(noted, calls)?;
            self.seen += 1;
        }
        Ok(())
    }

    fn learn_one(&mut self, noted: &Noted, calls: &mut Calls) -> Result<(), String> {
        let now = noted.at;
        match &noted.entry {
            Entry::Tx { writes, is_refused } => on_tx::landed(self, (writes, *is_refused), now),
            Entry::Op(op) => on_disk::op(self, op),
            Entry::Held(name, file) => {
                on_disk::held(self, name, file.as_deref());
                Ok(())
            }
            Entry::Event(event) => {
                if let DomainEvent::JobState {
                    job,
                    previous: State::Verifying,
                    current: State::Paused { .. },
                    ..
                } = event
                {
                    self.verify_paused.insert(*job);
                }
                self.mirror.take(event, &self.rows)
            }
            Entry::Began(n) => {
                self.began(*n, now);
                Ok(())
            }
            Entry::Answered(n) => self.answered(*n, calls, now),
            Entry::Ended => {
                self.ended();
                Ok(())
            }
            Entry::AfterStop(what) => Err(format!("{what} came from a process after its stop returned")),
            Entry::Up => super::owed::check_started(self),
            Entry::Started => {
                self.started();
                Ok(())
            }
        }
    }

    fn started(&mut self) {
        self.owed.is_starting = true;
        self.is_alive = true;
        self.stop_began = None;
        self.stranded.clear();
        self.mirror.connect(&self.rows);
    }

    fn began(&mut self, n: usize, now: Duration) {
        if let Some(kind) = self.kinds.get(&n).cloned() {
            self.pause_began(n, &kind);
        }
        match self.kinds.get(&n).cloned() {
            Some(Kind::Remove {
                ids,
                data,
                expect,
                into,
            }) => self.remove_began(n, (ids, data, expect), (into, now)),
            Some(Kind::Restore(undo)) => self.begin_restore(n, undo, now),
            Some(Kind::Stop) => {
                if !self.restoring.is_empty() {
                    self.coverage.count("stop beside a restore");
                }
                self.stop_began = Some(now);
            }
            Some(Kind::Add(link)) => {
                let wanted = super::on_others::plain(&link);
                // A name maybe held as the add began may be let go before
                // it answers, and its numbered name is then as right.
                let is_disturbed = self.is_name_maybe_taken(&wanted, None, now);
                let adding = super::oracle::Adding {
                    wanted,
                    began: now,
                    is_disturbed,
                };
                self.adding.insert(n, adding);
            }
            _ => {}
        }
    }

    /// Call `n` began removing `ids` into `into`, if given.
    fn remove_began(
        &mut self,
        n: usize,
        (ids, data, expect): (Vec<JobId>, Data, Option<Group>),
        (into, now): (Option<RemovalId>, Duration),
    ) {
        let into_open = into.map_or(Open::Surely, |undo| self.use_undo(undo, now));
        let mut seen = HashSet::default();
        let ids: Vec<_> = ids.into_iter().filter(|id| seen.insert(*id)).collect();
        let mut removing = Removing {
            absent: ids.iter().filter(|id| !self.rows.has(**id)).copied().collect(),
            unfit: HashSet::default(),
            contested: HashSet::default(),
            refused: None,
            is_dropped: false,
            ids,
            data,
            expect,
            into,
            into_open,
        };
        self.contest(&mut removing);
        // A restore running can find the removal empty before this adds to it.
        let restoring = self
            .restoring
            .values_mut()
            .filter(|restoring| into == Some(restoring.undo));
        restoring.for_each(|restoring| restoring.is_alone = false);
        self.removing.insert(n, removing);
        self.meet_placing();
    }

    /// Notes which of `removing`'s jobs are unfit now, and which another
    /// removal running names, on both.
    fn contest(&mut self, removing: &mut Removing) {
        for id in &removing.ids {
            let row = self.rows.get(*id);
            if row.is_some_and(|row| !spec::admits(removing.expect, row.state)) {
                removing.unfit.insert(*id);
            }
        }
        for other in self.removing.values_mut() {
            let shared: Vec<_> = removing
                .ids
                .iter()
                .filter(|id| other.ids.contains(id))
                .copied()
                .collect();
            other.contested.extend(&shared);
            removing.contested.extend(shared);
        }
    }

    fn begin_restore(&mut self, n: usize, undo: RemovalId, now: Duration) {
        let open = self.use_undo(undo, now);
        let is_alone = !self.restoring.values().any(|other| other.undo == undo);
        if self.removing.values().any(|one| one.into == Some(undo)) {
            self.coverage.count("restore beside a removal into it");
        }
        for other in self.restoring.values_mut().filter(|other| other.undo == undo) {
            other.is_alone = false;
            other.owed.clear();
        }
        let restoring = Restoring {
            undo,
            open,
            held: self.held(undo),
            owed: match is_alone && open == Open::Surely {
                true => self.owed(undo),
                false => Vec::new(),
            },
            is_alone: is_alone && !self.removing.values().any(|one| one.into == Some(undo)),
            is_refused: false,
            is_dropped: false,
        };
        self.restoring.insert(n, restoring);
    }

    /// A call begins to use removal `undo` at `now`: whether it surely was open.
    fn use_undo(&mut self, undo: RemovalId, now: Duration) -> Open {
        let Some(known) = self.undos.get_mut(undo) else {
            return Open::Not;
        };
        if known.is_surely_open(now) {
            known.uses += 1;
            return Open::Surely;
        }
        if known.is_surely_closed(now) {
            return Open::Not;
        }
        known.is_uncertain = true;
        Open::Unknown
    }

    fn answered(&mut self, n: usize, calls: &mut Calls, now: Duration) -> Result<(), String> {
        if self.dropped.contains(&n) {
            return Ok(());
        }
        let (kind, reply) = calls
            .take_reply(n)
            .ok_or(format!("call {n} answered with no reply"))?;
        self.kinds.remove(&n);
        match kind {
            Kind::Remove { .. } => on_removed::answered(self, n, reply, now),
            Kind::Restore(_) => on_restored::answered(self, n, reply, now),
            _ => super::on_others::answered(self, (n, kind), reply, now),
        }
    }

    /// The process ended: its calls never answer, its work stops where it
    /// is, and every Undo goes with it.
    pub fn ended(&mut self) {
        self.is_alive = false;
        self.owed.ended();
        self.held_parts.clear();
        // A pause owed lives in the process.
        self.pausing = super::on_pause::Pausing::default();
        for one in &mut self.taken {
            if one.outcome == Outcome::Pending {
                one.outcome = Outcome::Cut;
                self.coverage.count("crash after commit");
            }
            one.is_ended = true;
        }
        if !self.restoring.is_empty() {
            self.coverage.count("crash mid-restore");
        }
        self.undos.end_all();
        self.removing.clear();
        self.restoring.clear();
        self.adding.clear();
        self.dropped.extend(self.kinds.drain().map(|(n, _)| n));
    }
}
