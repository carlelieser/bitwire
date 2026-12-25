//! Which commits [`super::faulty_state::FaultyState`] refuses for the
//! setting they write: the first few pass, every one after them fails.

use std::sync::Mutex;

use bw_core::ports::StateWrite;

#[derive(Default)]
pub struct RefusedWrites(Mutex<Option<(&'static str, usize)>>);

impl RefusedWrites {
    /// Lets the next `passing` commits that write the setting `key` through
    /// and refuses every one after them.
    pub fn refuse(&self, key: &'static str, passing: usize) {
        *self.0.lock().expect("refused writes lock") = Some((key, passing));
    }

    /// Whether the commit of `writes` is refused, counting it if it passes.
    pub fn is_refused(&self, writes: &[StateWrite]) -> bool {
        let mut refused = self.0.lock().expect("refused writes lock");
        let Some((refused, passing)) = refused.as_mut() else {
            return false;
        };
        let is_written = writes.iter().any(|write| match write {
            StateWrite::PutSetting { key, .. } | StateWrite::DeleteSetting(key) => key.as_str() == *refused,
            _ => false,
        });
        if !is_written || *passing > 0 {
            *passing = passing.saturating_sub(usize::from(is_written));
            return false;
        }
        true
    }
}
