//! The view's requests, each answered after the events received before it
//! are applied, and a change it closes sent before its reply (A-62).

use super::reads::members;
use super::run::Actor;
use super::{Opening, Snapshot, ViewOp, ViewOutbound, ViewReply, ViewRequest};
use crate::AppError;
use crate::views::key::ViewQuery;
use crate::views::selection::{SelectOp, Target};
use crate::views::view::View;

impl Actor {
    /// Reads the view's members and makes the window the opening asks for.
    pub(super) async fn opened(&mut self, opening: Opening) -> Result<Snapshot, AppError> {
        let jobs = self.read_members(&opening.query).await?;
        self.view = View::open(opening.query, &members(&*self.ports.readings, &jobs));
        let moved = self.view.set_window(opening.offset, opening.count);
        self.window = (moved.offset, opening.count);
        let selection = self.view.totals();
        self.snapshot(self.view.version(), selection).await
    }

    pub(super) async fn serve(&mut self, request: ViewRequest) {
        self.catch_up().await;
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
            ViewOp::Select { op, target } => self.select(op, &target).await,
            ViewOp::Selected { after, limit } => Ok(ViewReply::Page(self.view.selected_page(after, limit))),
        }
    }

    /// Moves the window; a change still pending goes first, a reset over
    /// the new window (A-135 Q1).
    async fn window(&mut self, offset: usize, count: usize) -> Result<ViewReply, AppError> {
        let moved = self.view.set_window(offset, count);
        self.window = (moved.offset, count);
        if let Some(closed) = moved.closed {
            self.send_emitted(closed).await;
        }
        Ok(ViewReply::Window {
            version: self.view.version(),
            total: self.view.total(),
            outside_count: self.view.outside_count(),
            offset: moved.offset,
            jobs: self.jobs(&moved.entered).await?,
            ids: moved.ids,
        })
    }

    /// A new query, or a live sort taken again, is sent as a reset before
    /// the reply.
    async fn update(&mut self, query: ViewQuery) -> Result<ViewReply, AppError> {
        if !self.view.is_unchanged_by(&query) {
            let jobs = self.read_members(&query).await?;
            self.view.update(query, &members(&*self.ports.readings, &jobs));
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
