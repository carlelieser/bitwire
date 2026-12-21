//! The input of every job, so the clipboard monitor can leave out a link a
//! job already has (FEATURES F-1.2).

use std::collections::HashMap;

#[derive(Default)]
pub struct Inputs {
    by_job: HashMap<String, String>,
    /// How many jobs have each input.
    counts: HashMap<String, usize>,
}

impl Inputs {
    pub fn put(&mut self, id: &str, input: &str) {
        if self.by_job.get(id).is_some_and(|known| known == input) {
            return;
        }
        self.remove(id);
        self.by_job.insert(id.to_owned(), input.to_owned());
        *self.counts.entry(input.to_owned()).or_default() += 1;
    }

    pub fn remove(&mut self, id: &str) {
        let Some(input) = self.by_job.remove(id) else {
            return;
        };
        if let Some(count) = self.counts.get_mut(&input) {
            *count -= 1;
            if *count == 0 {
                self.counts.remove(&input);
            }
        }
    }

    pub fn contains(&self, input: &str) -> bool {
        self.counts.contains_key(input)
    }
}
