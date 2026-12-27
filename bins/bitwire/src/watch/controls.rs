//! What each key press does to the [`Watch`] state, and the engine call it
//! may ask for. Navigation moves the selection; the control keys ask for a
//! verb on the selected job; the rest reshape the screen.

use bw_core::job::JobState;

use super::{Mode, Pending, Watch, keys};

impl Watch {
    /// Handle a key's action. The [`Pending`] returned is the engine call the
    /// screen is now sure of, if the key asked for one.
    pub fn press(&mut self, action: keys::Action) -> Option<Pending> {
        use keys::Action;
        match action {
            Action::Up => {
                self.slide(-1);
                None
            }
            Action::Down => {
                self.slide(1);
                None
            }
            Action::PauseResume => self.toggle(),
            Action::Retry => self.retry(),
            Action::Remove => self.begin_remove(),
            Action::ConfirmYes => self.finish_remove(),
            Action::ConfirmNo | Action::Dismiss => self.settle(),
            Action::StartFilter => self.begin_filter(),
            Action::FilterChar(c) => self.type_filter(c),
            Action::FilterBackspace => self.erase_filter(),
            Action::FilterSubmit => self.end_filter(),
            Action::CycleSort => self.cycle_sort(),
            Action::Help => self.open_help(),
            Action::Quit | Action::Interrupt | Action::None => None,
        }
    }

    fn slide(&mut self, delta: isize) {
        let last = self.displayed().len().saturating_sub(1);
        let now = self.selected.min(last) as isize;
        self.selected = (now + delta).clamp(0, last as isize) as usize;
    }

    fn keep_selection(&mut self) {
        let last = self.displayed().len().saturating_sub(1);
        self.selected = self.selected.min(last);
    }

    fn begin_filter(&mut self) -> Option<Pending> {
        self.mode = Mode::Filtering;
        None
    }

    fn type_filter(&mut self, c: char) -> Option<Pending> {
        self.filter.push(c);
        self.keep_selection();
        None
    }

    fn erase_filter(&mut self) -> Option<Pending> {
        self.filter.pop();
        self.keep_selection();
        None
    }

    fn end_filter(&mut self) -> Option<Pending> {
        self.mode = Mode::Normal;
        None
    }

    fn cycle_sort(&mut self) -> Option<Pending> {
        self.sort = self.sort.next();
        self.keep_selection();
        None
    }

    fn open_help(&mut self) -> Option<Pending> {
        self.mode = Mode::Help;
        None
    }

    fn settle(&mut self) -> Option<Pending> {
        self.mode = Mode::Normal;
        self.confirming = None;
        None
    }

    fn toggle(&mut self) -> Option<Pending> {
        let job = self.selected_job()?;
        let id = job.id.clone();
        Some(match job.state {
            JobState::Paused => Pending::Resume(id),
            _ => Pending::Pause(id),
        })
    }

    fn retry(&mut self) -> Option<Pending> {
        Some(Pending::Retry(self.selected_job()?.id.clone()))
    }

    fn begin_remove(&mut self) -> Option<Pending> {
        let job = self.selected_job()?;
        self.confirming = Some(job.id.clone());
        self.mode = Mode::Confirming;
        None
    }

    fn finish_remove(&mut self) -> Option<Pending> {
        let id = self.confirming.take()?;
        self.mode = Mode::Normal;
        Some(Pending::Remove(id))
    }
}
