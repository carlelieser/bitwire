//! What the selection adds up to, and what of it was told: by a change,
//! a reset, or a select's reply.

use bw_core::ids::JobId;

use super::View;
use crate::views::selection::{Totals, TotalsNews};

impl View {
    pub fn is_selected(&self, id: JobId) -> bool {
        self.selected.contains_key(&id)
    }

    /// What the selection adds up to now.
    pub fn totals(&self) -> Totals {
        let outside = u64::try_from(self.outside.len()).expect("rows fit u64");
        self.sums.totals(outside)
    }

    /// What the totals hold now that was not told.
    pub fn totals_news(&self) -> TotalsNews {
        self.totals().news_since(&self.told)
    }

    /// The totals, as told now.
    pub(super) fn tell(&mut self) -> Totals {
        self.told = self.totals();
        self.told.clone()
    }
}
