//! An attempt that meets a removal's mark waits for the unmark, or for the
//! stop that ends it once the removal takes the job: so a job the removal
//! gives back goes on from where it was, its task never gone (ARCHITECTURE
//! §9.2).

use bw_core::job::Event;

use super::Attempt;
use crate::AppError;
use crate::actor::Halt;
use crate::jobs::Placed;

impl<'a> Attempt<'a> {
    /// Returns once no removal has the job marked; a stop ends the wait.
    pub(crate) async fn while_marked(&mut self) -> Result<(), Halt> {
        let shared = self.shared;
        self.until_stopped(shared.jobs.until_unmarked(self.id)).await
    }

    /// Applies `event`, which starts the job again, once no removal has the
    /// job marked; a mark that lands first is waited out the same way.
    pub(crate) async fn start_again(&mut self, event: Event, command: &'static str) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        loop {
            self.while_marked().await?;
            match jobs.apply(self.id, event, command).await {
                Ok(_) => return Ok(()),
                Err(AppError::NotAllowed { .. }) if jobs.is_being_removed(self.id) => {}
                Err(AppError::DataFolderFull { .. }) => return Err(Halt::DataFolderFull),
                Err(_) => return Err(Halt::Gone),
            }
        }
    }

    /// The job placing its file, once no removal has it marked.
    pub(super) async fn placing(&mut self) -> Result<Placed<'a>, Halt> {
        let shared = self.shared;
        loop {
            if let Some(placed) = shared.jobs.begin_placing(self.id).await {
                return Ok(placed);
            }
            self.while_marked().await?;
        }
    }
}
