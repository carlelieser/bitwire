//! Scenes of a call made beside a removal or a restore held at a gate: a
//! stop, a restore of the removal moving its files, and an update of a job
//! the removal surely has marked.

use bw_app::{Data, Removal};
use bw_core::ids::JobId;
use bw_core::job::State;

use super::calls::Kind;
use super::draws::Scene;
use super::fence::Gate;
use super::rng::Draw;
use super::steps::{DATA, Step};

impl Scene<'_> {
    /// A stop while a restore waits at a gate, which the stop waits for.
    pub fn stop_beside_restore(&self) -> Option<Step> {
        let is_restoring = !self.oracle.restoring.is_empty();
        let is_held = !self.world.gates.held().is_empty();
        (is_restoring && is_held).then_some(Step::Stop)
    }

    /// A restore of a removal whose batch still moves its files, or such
    /// a removal: a finished job into a removal open, its trash held.
    pub fn restore_while_moving(&self, draw: &mut Draw) -> Option<Step> {
        let is_trash_held = self.world.gates.held().contains(&Gate::Trash);
        let moving = self.oracle.removing.values().filter_map(|removing| removing.into);
        if let Some(undo) = moving.into_iter().find(|_| is_trash_held) {
            return Some(Step::Restore {
                undo,
                hold: None,
                is_untrash_refused: false,
            });
        }
        let now = self.world.clock.elapsed();
        let open: Vec<_> = self
            .oracle
            .undos
            .ids()
            .into_iter()
            .filter(|undo| self.oracle.undos.is_surely_open(*undo, now))
            .collect();
        let undo = *draw.pick(&open)?;
        let complete = self.listed(|job| job.state == State::Complete);
        Some(Step::Remove {
            ids: vec![*draw.pick(&complete)?],
            removal: Removal {
                data: Data::Delete,
                expect: None,
            },
            into: Some(undo),
            hold: Some(Gate::Trash),
        })
    }

    /// An update of a job a removal holds at its read, after its mark, or
    /// such a removal. No transfer reads a job that does not run, and no
    /// other call runs, so the read held is the removal's.
    pub fn update_marked(&self, draw: &mut Draw) -> Option<Step> {
        let is_still =
            |state: State| matches!(state, State::Complete | State::Failed(_) | State::Paused { .. });
        let held = self.world.gates.held();
        let kinds = &self.oracle.kinds;
        let removal = kinds.values().find_map(|kind| match kind {
            Kind::Remove { ids, .. } => Some(ids),
            _ => None,
        });
        let oracle = self.oracle;
        let is_alone = kinds.len() == 1 && oracle.removing.len() == 1 && oracle.restoring.is_empty();
        let marked = removal.filter(|_| is_alone).and_then(|ids| {
            let is_read_held = |id: &&JobId| held.contains(&Gate::ReadOf(**id));
            ids.iter().find(is_read_held).copied()
        });
        let is_marked = |id: JobId| self.oracle.rows.get(id).is_some_and(|job| is_still(job.state));
        if let Some(job) = marked.filter(|id| is_marked(*id)) {
            return Some(Step::Update { job, is_marked: true });
        }
        let still = self.listed(|job| is_still(job.state));
        let job = *draw.pick(&still)?;
        Some(Step::Remove {
            ids: vec![job],
            removal: Removal {
                data: DATA[draw.below(DATA.len())],
                expect: None,
            },
            into: None,
            hold: Some(Gate::ReadOf(job)),
        })
    }
}
