//! The macOS pasteboard. From macOS 15.4 an app that reads the pasteboard
//! may get an alert, so it first asks whether a link is there with the
//! `detect` methods, which never do (FEATURES F-1.2).
#![allow(
    unsafe_code,
    reason = "the pasteboard detection and the constants of Cocoa have no safe form"
)]

use std::ffi::c_char;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::sel;
use objc2_app_kit::{NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardTypeString};
use objc2_foundation::{NSError, NSSet, NSString};
use tokio::sync::oneshot;

use super::{Access, Read};

/// The names of the patterns that stand for a link; the system's constants of these names exist from macOS 15.4.
const LINK_PATTERNS: [&[u8]; 2] = [
    b"NSPasteboardDetectionPatternProbableWebURL\0",
    b"NSPasteboardDetectionPatternLink\0",
];

pub fn change_count() -> Result<i64, String> {
    i64::try_from(NSPasteboard::generalPasteboard().changeCount())
        .map_err(|_| "The pasteboard's change count is out of range.".to_owned())
}

/// Whether the person told macOS that Bitwire may never read the pasteboard.
pub fn is_always_denied(behavior: NSPasteboardAccessBehavior) -> bool {
    behavior == NSPasteboardAccessBehavior::AlwaysDeny
}

pub fn access() -> Access {
    let board = NSPasteboard::generalPasteboard();
    if board.respondsToSelector(sel!(accessBehavior)) && is_always_denied(board.accessBehavior()) {
        return Access::Blocked;
    }
    Access::Allowed
}

pub async fn read() -> Result<Read, String> {
    if let Some(answer) = ask_for_links() {
        let has_link = answer
            .await
            .map_err(|_| "The pasteboard never answered.".to_owned())?
            .map_err(|reason| format!("The pasteboard can't say what it holds: {reason}."))?;
        if !has_link {
            return Ok(Read::None);
        }
    }
    Ok(text())
}

fn text() -> Read {
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: the constant is the system's own and lives as long as the process.
    let text = board.stringForType(unsafe { NSPasteboardTypeString });
    text.map_or(Read::None, |text| Read::Text {
        text: text.to_string(),
    })
}

/// Asks whether a link is there, without reading it. `None` where the system has no way to ask, and so no alert to avoid.
fn ask_for_links() -> Option<oneshot::Receiver<Result<bool, String>>> {
    let board = NSPasteboard::generalPasteboard();
    if !board.respondsToSelector(sel!(detectPatternsForPatterns:completionHandler:)) {
        return None;
    }
    let patterns: Vec<Retained<NSString>> = LINK_PATTERNS.iter().filter_map(|name| pattern(name)).collect();
    if patterns.is_empty() {
        return None;
    }
    let wanted = NSSet::from_retained_slice(&patterns);
    let (sender, answer) = oneshot::channel();
    let sender = Mutex::new(Some(sender));
    let done = RcBlock::new(move |matched: *mut NSSet<NSString>, error: *mut NSError| {
        // SAFETY: the system passes either a set or an error, alive for this call.
        let found = match unsafe { matched.as_ref() } {
            Some(matched) => Ok(matched.count() > 0),
            None => Err(unsafe { error.as_ref() }.map_or_else(
                || "unknown".to_owned(),
                |error| error.localizedDescription().to_string(),
            )),
        };
        if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
            drop(sender.send(found));
        }
    });
    board.detectPatternsForPatterns_completionHandler(&wanted, &done);
    Some(answer)
}

/// The system's constant `name`, looked up at run time so a Mac without it still starts Bitwire.
fn pattern(name: &[u8]) -> Option<Retained<NSString>> {
    // SAFETY: `name` ends in NUL; a found symbol is a variable that holds an `NSString`.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr().cast::<c_char>()) };
    let constant = unsafe { symbol.cast::<*const NSString>().as_ref() }?;
    unsafe { Retained::retain(constant.cast_mut()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_always_deny_blocks() {
        assert!(is_always_denied(NSPasteboardAccessBehavior::AlwaysDeny));
        for behavior in [
            NSPasteboardAccessBehavior::Default,
            NSPasteboardAccessBehavior::Ask,
            NSPasteboardAccessBehavior::AlwaysAllow,
        ] {
            assert!(!is_always_denied(behavior));
        }
    }
}
