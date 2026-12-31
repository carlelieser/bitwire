use std::time::Duration;

use bw_core::ids::JobId;

use super::run::Actor;
use crate::AppError;
use crate::views::key::ViewQuery;
use crate::views::selection::TotalsNews;
use crate::views::view::Keys;

pub(super) const FLUSH: Duration = Duration::from_millis(100);

const BYTES_HELD: Duration = Duration::from_secs(1);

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

    /// A failed read leaves the view to be read whole at the next flush.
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

    async fn rebuild(&mut self) -> Result<(), AppError> {
        self.is_lagged = false;
        let query = self.view.query().clone();
        if let Some((keys, _dropped)) = self.read_keys(&query).await? {
            self.reload(query, keys);
            for job in self.view.rows(0, self.view.outside_count()) {
                self.touch(Some(job));
            }
        }
        Ok(())
    }

    pub(super) fn reload(&mut self, query: ViewQuery, keys: Keys) {
        self.view.reload(query, keys);
    }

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

    pub(super) fn has_news(&self) -> bool {
        self.view.has_rows_pending() || self.view.totals_news() != TotalsNews::None
    }
}
