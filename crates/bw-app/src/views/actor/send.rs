//! Writing to the sink: a change or reset as the client reads it, in order,
//! and holding what a full queue refused until it has room (A-108 A7).

use std::collections::HashSet;

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::run::Actor;
use super::{Changed, Refused, Snapshot, ViewOutbound};
use crate::AppError;
use crate::views::change::Emitted;
use crate::views::selection::{Totals, TotalsNews};

impl Actor {
    /// Takes what the view gathered and sends it.
    pub(super) async fn send_change(&mut self) {
        self.bytes_at = None;
        if let Some(emitted) = self.view.take() {
            self.send_emitted(emitted).await;
        }
    }

    /// Sends `emitted` with the jobs it shows; when they cannot be read,
    /// a reset follows in its place.
    pub(super) async fn send_emitted(&mut self, emitted: Emitted) {
        match self.outbound(emitted).await {
            Ok(message) => self.send(message),
            Err(error) => self.failed(&error),
        }
    }

    /// Sends `message` after anything refused before it, or holds it; drops
    /// it once the client is gone or closed the view.
    pub(super) fn send(&mut self, message: ViewOutbound) {
        if self.is_gone || self.is_closed() {
            return;
        }
        if !self.refused.is_empty() {
            return self.refused.push_back(message);
        }
        match self.sink.try_send(message) {
            Ok(()) => {}
            Err(Refused::Full(message)) => self.refused.push_back(*message),
            Err(Refused::Closed) => self.is_gone = true,
        }
    }

    /// The sink has room: what it refused goes now, unless that is one
    /// change and the view gathered more since, which one reset replaces.
    pub(super) async fn resend(&mut self) {
        let is_one = self.refused.len() == 1;
        let is_change = matches!(self.refused.front(), Some(ViewOutbound::Changed(_)));
        if is_one && is_change && self.has_news() {
            self.refused.clear();
            self.view.reset();
            return self.send_change().await;
        }
        while let Some(message) = self.refused.pop_front() {
            match self.sink.try_send(message) {
                Ok(()) => {}
                Err(Refused::Full(message)) => return self.refused.push_front(*message),
                Err(Refused::Closed) => {
                    self.is_gone = true;
                    return;
                }
            }
        }
        self.tell().await;
    }

    async fn outbound(&mut self, emitted: Emitted) -> Result<ViewOutbound, AppError> {
        let (base, version, ops, entered, changed, selection, news) = match emitted {
            Emitted::Reset { version, selection } => {
                return Ok(ViewOutbound::Reset(self.snapshot(version, selection).await?));
            }
            Emitted::Changed {
                base,
                version,
                ops,
                entered,
                changed,
                selection,
                news,
            } => (base, version, ops, entered, changed, selection, news),
        };
        let shown: Vec<JobId> = entered.into_iter().chain(changed).collect();
        let jobs = self.jobs(&shown).await?;
        self.shown_now(&jobs);
        Ok(ViewOutbound::Changed(Changed {
            base,
            version,
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            ops,
            jobs,
            selection: (news != TotalsNews::None).then_some(selection),
        }))
    }

    /// The view whole at `version`, over the window the client asked for
    /// last, landed as [`View::set_window`] lands one, ending at the last
    /// row (A-135 Q3).
    ///
    /// [`View::set_window`]: crate::views::View::set_window
    pub(super) async fn snapshot(&mut self, version: u64, selection: Totals) -> Result<Snapshot, AppError> {
        let (offset, count) = self.window;
        let moved = self.view.set_window(offset, count);
        debug_assert!(moved.closed.is_none(), "a snapshot follows a take");
        self.window.0 = moved.offset;
        let jobs = self.jobs(&moved.ids).await?;
        self.shown.clear();
        self.shown_now(&jobs);
        Ok(Snapshot {
            version,
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            offset: moved.offset,
            ids: moved.ids,
            jobs,
            selection,
        })
    }

    /// Notes `jobs` as the client holds them now, and forgets the jobs of
    /// rows no longer in the window.
    pub(super) fn shown_now(&mut self, jobs: &[JobRecord]) {
        let (offset, count) = self.window;
        let rows: HashSet<JobId> = self.view.rows(offset, count).into_iter().collect();
        let sent = jobs.iter().map(|job| (job.id, job.clone()));
        self.shown.extend(sent);
        self.shown.retain(|id, _| rows.contains(id));
    }
}
