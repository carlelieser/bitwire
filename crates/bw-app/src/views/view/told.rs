use bw_core::ids::JobId;

use super::View;
use crate::views::selection::{Totals, TotalsNews};

impl View {
    pub fn is_selected(&self, id: JobId) -> bool {
        self.selected.contains_key(&id)
    }

    pub fn totals(&self) -> Totals {
        let outside = u64::try_from(self.outside.len()).expect("rows fit u64");
        self.sums.totals(outside)
    }

    pub fn totals_news(&self) -> TotalsNews {
        self.totals().news_since(&self.told)
    }

    pub(super) fn tell(&mut self) -> Totals {
        self.told = self.totals();
        self.told.clone()
    }
}
