//! The Linux clipboard. X11 and Wayland compositors with a data-control
//! protocol (`ext-data-control-v1`, `wlr-data-control`) let any app read it;
//! the system gives no change count, so each look counts a difference.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, PoisonError};

use super::{Access, Read};

/// What the last look found, and how many differences were seen.
#[derive(Default)]
struct Seen {
    text: Option<String>,
    count: i64,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { text: None, count: 0 });

fn fingerprint(text: Option<&str>) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Counts `text` as a change when it differs from what was seen last.
fn count_difference(seen: &mut Seen, text: Option<String>) -> i64 {
    if fingerprint(seen.text.as_deref()) != fingerprint(text.as_deref()) {
        seen.count += 1;
        seen.text = text;
    }
    seen.count
}

fn look() -> Result<Option<String>, String> {
    let mut board =
        arboard::Clipboard::new().map_err(|error| format!("The clipboard can't be opened: {error}."))?;
    match board.get_text() {
        Ok(text) => Ok(Some(text)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(format!("The clipboard can't be read: {error}.")),
    }
}

pub fn change_count() -> Result<i64, String> {
    let text = look()?;
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(count_difference(&mut seen, text))
}

#[allow(clippy::unused_async)]
pub async fn read() -> Result<Read, String> {
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(seen.text.clone().map_or(Read::None, |text| Read::Text { text }))
}

/// On Wayland, a compositor with neither data-control protocol shows the clipboard to a focused window only.
pub fn access() -> Access {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    if is_wayland && arboard::Clipboard::new().is_err() {
        return Access::FocusedOnly;
    }
    Access::Allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_moves_the_count_and_the_same_text_does_not() {
        let mut seen = Seen::default();

        let first = count_difference(&mut seen, Some("a".to_owned()));
        let again = count_difference(&mut seen, Some("a".to_owned()));
        let changed = count_difference(&mut seen, Some("b".to_owned()));
        let emptied = count_difference(&mut seen, None);

        assert_eq!([first, again, changed, emptied], [1, 1, 2, 3]);
    }
}
