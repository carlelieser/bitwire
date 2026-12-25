use bw_core::time::Timestamp;

const EXTENSION: &str = ".json";
/// Renamed to the report's name once it is whole.
pub(super) const PARTIAL: &str = ".partial";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub time: Timestamp,
    pub pid: u32,
    pub counter: u64,
    name: String,
}

impl Saved {
    pub(super) fn new(time: Timestamp, pid: u32, counter: u64) -> Self {
        let seconds = time.0.max(0);
        Self {
            time: Timestamp(seconds),
            pid,
            counter,
            name: format!("{seconds}-{pid}-{counter}{EXTENSION}"),
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        let mut parts = name.strip_suffix(EXTENSION)?.split('-');
        let (Some(time), Some(pid), Some(counter), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let saved = Self::new(Timestamp(number(time)?), number(pid)?, number(counter)?);
        // Digits as this module writes them, with no zero before them.
        (saved.name == name).then_some(saved)
    }

    pub(super) fn of_file(name: &str) -> Option<Self> {
        let Some(finished) = name.strip_suffix(PARTIAL) else {
            return Self::named(name);
        };
        let partial = Self::named(finished)?;
        Some(Self {
            name: name.to_owned(),
            ..partial
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn is_listed_before(&self, other: &Self) -> std::cmp::Ordering {
        let order = |saved: &Self| (saved.pid, saved.counter);
        other.time.cmp(&self.time).then(order(self).cmp(&order(other)))
    }
}

pub(super) fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    let is_digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    text.parse().ok().filter(|_| is_digits)
}
