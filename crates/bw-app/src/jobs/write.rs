//! Every commit the engine makes to its store goes through [`Jobs::write`].

use bw_core::ports::{StateError, StateWrite};

use super::Jobs;

impl Jobs {
    /// Stores `writes` in one commit. The caller holds whatever lock the
    /// writes need.
    pub async fn write(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        self.state.commit(writes).await.map(drop)
    }
}
