//! Writing to the sink: a change or reset as the client reads it, in order,
//! and holding what a full queue refused until it has room (A-108 A7).

use bw_core::ids::JobId;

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
            Err(_) => self.lagged(),
        }
    }

    /// Sends `message` after anything refused before it, or holds it.
    pub(super) fn send(&mut self, message: ViewOutbound) {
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
        Ok(ViewOutbound::Changed(Changed {
            base,
            version,
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            ops,
            jobs: self.jobs(&shown).await?,
            selection: (news != TotalsNews::None).then_some(selection),
        }))
    }

    /// The view whole at `version`, over the window the client asked for
    /// last.
    pub(super) async fn snapshot(&mut self, version: u64, selection: Totals) -> Result<Snapshot, AppError> {
        let (offset, count) = self.window;
        let ids = self.view.rows(offset, count);
        Ok(Snapshot {
            version,
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            offset,
            jobs: self.jobs(&ids).await?,
            ids,
            selection,
        })
    }
}
