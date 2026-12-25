//! A flush: the events received are applied by reading each job touched
//! as it is now, and what the view gathered is sent, rows at once and news
//! of the totals' bytes alone at most once a second (A-118, A-135).

use std::time::Duration;

use bw_core::ids::JobId;

use super::run::Actor;
use crate::AppError;
use crate::views::key::ViewQuery;
use crate::views::selection::TotalsNews;
use crate::views::view::Keys;

/// Changes are sent at most this often.
pub(super) const FLUSH: Duration = Duration::from_millis(100);

/// News of the totals' bytes alone waits this long for more to go with.
const BYTES_HELD: Duration = Duration::from_secs(1);

/// Past this many jobs touched at once, the view is read whole instead of
/// job by job.
const TOUCHED_MOST: usize = 10_000;

impl Actor {
    pub(super) async fn flush(&mut self) {
        self.flush_at = None;
        self.catch_up().await;
        self.tell().await;
        if !self.is_lagged {
            self.recovered();
        }
    }

    /// Applies the events received so far. A failed read leaves the view
    /// to be read whole at the next flush.
    pub(super) async fn catch_up(&mut self) {
        if let Err(error) = self.apply().await {
            self.failed(&error);
        }
    }

    async fn apply(&mut self) -> Result<(), AppError> {
        if self.touched.len() > TOUCHED_MOST {
            self.is_lagged = true;
        }
        if self.is_lagged {
            self.touched.clear();
            self.rebuild().await?;
        }
        let ids: Vec<JobId> = self.touched.drain().collect();
        self.refresh(&ids).await
    }

    /// Reads the view whole again, keeping its selection; the selected
    /// jobs it does not match are read again at once.
    async fn rebuild(&mut self) -> Result<(), AppError> {
        self.is_lagged = false;
        let query = self.view.query().clone();
        if let Some(keys) = self.read_keys(&query).await? {
            self.reload(query, keys);
        }
        Ok(())
    }

    /// Takes in the view read whole; the selected jobs it does not match
    /// are read again, at once in a flush, or at the next one.
    pub(super) fn reload(&mut self, query: ViewQuery, keys: Keys) {
        self.view.reload(query, keys);
        for job in self.view.rows(0, self.view.outside_count()) {
            self.touch(Some(job));
        }
    }

    /// Sends what the view gathered, unless the sink is full or all it
    /// gathered is news of the totals' bytes, which waits up to
    /// [`BYTES_HELD`].
    pub(super) async fn tell(&mut self) {
        if !self.refused.is_empty() {
            return;
        }
        let is_bytes_only = self.view.totals_news() == TotalsNews::BytesOnly;
        if is_bytes_only && !self.view.has_rows_pending() {
            let at = self.ports.clock.now() + BYTES_HELD;
            self.bytes_at.get_or_insert(at);
            return;
        }
        self.send_change().await;
    }

    /// Whether the view gathered anything to send.
    pub(super) fn has_news(&self) -> bool {
        self.view.has_rows_pending() || self.view.totals_news() != TotalsNews::None
    }
}
