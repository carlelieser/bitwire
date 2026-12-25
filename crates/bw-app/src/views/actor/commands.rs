//! The view's requests, each answered after the events received before it
//! are applied and the change they made is sent, so a reply names the
//! version it describes: a change a window closes, or a reset an update
//! makes, goes before its reply, and so does the change pending before a
//! select, a page of the selection, or an update that changes nothing
//! (A-62).

use super::run::Actor;
use super::{Opening, Snapshot, ViewOp, ViewOutbound, ViewReply, ViewRequest};
use crate::AppError;
use crate::views::key::ViewQuery;
use crate::views::selection::{SelectOp, Target};
use crate::views::view::View;

impl Actor {
    /// Reads the view's members and makes the window the opening asks for;
    /// none once the client closed the view.
    pub(super) async fn opened(&mut self, opening: Opening) -> Result<Option<Snapshot>, AppError> {
        let Some(keys) = self.read_keys(&opening.query).await? else {
            return Ok(None);
        };
        self.view = View::open_with(opening.query, keys);
        self.window = (opening.offset, opening.count);
        let selection = self.view.totals();
        self.snapshot(self.view.version(), selection).await.map(Some)
    }

    /// Answers `request`; during a run of failed reads, on the view as it
    /// is, as the next try waits for its time.
    pub(super) async fn serve(&mut self, request: ViewRequest) {
        if self.failures == 0 {
            self.catch_up().await;
        }
        let reply = self.answer(request.op).await.unwrap_or_else(ViewReply::Failed);
        self.send(ViewOutbound::Reply {
            request: request.id,
            reply,
        });
        if self.has_news() {
            self.due();
        }
    }

    async fn answer(&mut self, op: ViewOp) -> Result<ViewReply, AppError> {
        match op {
            ViewOp::Window { offset, count } => self.window(offset, count).await,
            ViewOp::Update(query) => self.update(query).await,
            ViewOp::Select { op, target } => {
                self.send_pending().await;
                self.select(op, &target).await
            }
            ViewOp::Selected { after, limit } => {
                self.send_pending().await;
                Ok(ViewReply::Page(self.view.selected_page(after, limit)))
            }
        }
    }

    /// Sends the rows the events applied changed, before a reply that
    /// describes the view with them.
    async fn send_pending(&mut self) {
        if self.view.has_rows_pending() {
            self.send_change().await;
        }
    }

    /// Moves the window; a change still pending goes first, a reset over
    /// the new window (A-135 Q1). When the jobs that entered it cannot be
    /// read, a reset over it follows the failure.
    async fn window(&mut self, offset: usize, count: usize) -> Result<ViewReply, AppError> {
        let moved = self.view.set_window(offset, count);
        self.window = (moved.offset, count);
        if let Some(closed) = moved.closed {
            self.send_emitted(closed).await;
        }
        let jobs = match self.jobs(&moved.entered).await {
            Ok(jobs) => jobs,
            Err(error) => {
                self.view.reset();
                return Err(error);
            }
        };
        self.shown_now(&jobs);
        Ok(ViewReply::Window {
            version: self.view.version(),
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            offset: moved.offset,
            ids: moved.ids,
            jobs,
        })
    }

    /// A new query, or a live sort taken again, is sent as a reset before
    /// the reply; the selected jobs it does not match are read again at
    /// the next flush, as events about them may have been dropped while
    /// the view waited its turn to read.
    async fn update(&mut self, query: ViewQuery) -> Result<ViewReply, AppError> {
        if self.view.is_unchanged_by(&query) {
            self.send_pending().await;
        } else if let Some(keys) = self.read_keys(&query).await? {
            self.reload(query, keys);
            self.send_change().await;
        }
        Ok(ViewReply::Updated {
            version: self.view.version(),
        })
    }

    /// Selects with the facts read for the rows coming into the selection
    /// (A-121 Q3).
    async fn select(&mut self, op: SelectOp, target: &Target) -> Result<ViewReply, AppError> {
        let wanted = self.view.facts_wanted(op, target);
        let facts = self.facts_of(&wanted).await?;
        let selection = self.view.select(op, target, |id| facts.get(&id).copied());
        Ok(ViewReply::Selected {
            version: self.view.version(),
            selection,
        })
    }
}
