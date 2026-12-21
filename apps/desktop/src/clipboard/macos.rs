//! The macOS pasteboard. From macOS 15.4 a read may show the paste alert,
//! so the monitor first asks with the `detect` methods, which never do, and
//! reads only when a link is there (FEATURES F-1.2). Its types and change
//! count are not reads either.
#![allow(
    unsafe_code,
    reason = "the pasteboard detection and the constants of Cocoa have no safe form"
)]

use std::ffi::c_char;
use std::sync::Mutex;

use async_trait::async_trait;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::sel;
use objc2_app_kit::{NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardTypeString};
use objc2_foundation::{NSError, NSSet, NSString};
use tokio::sync::oneshot;

use super::board::{Access, Board};
use super::guard::{self, Copied, MAX_BYTES, Skip};

/// The names of the patterns that stand for a link; the system's constants of these names exist from macOS 15.4.
const LINK_PATTERNS: [&[u8]; 2] = [
    b"NSPasteboardDetectionPatternProbableWebURL\0",
    b"NSPasteboardDetectionPatternLink\0",
];

pub struct Pasteboard;

#[async_trait]
impl Board for Pasteboard {
    async fn access(&self) -> Result<Access, String> {
        let board = NSPasteboard::generalPasteboard();
        if !board.respondsToSelector(sel!(accessBehavior)) {
            return Ok(Access::Allowed);
        }
        Ok(access_of(board.accessBehavior()))
    }

    async fn change_count(&self) -> Result<u64, String> {
        u64::try_from(NSPasteboard::generalPasteboard().changeCount())
            .map_err(|_| "The pasteboard's change count is out of range.".to_owned())
    }

    async fn read(&self) -> Result<Copied, String> {
        if is_marked_private() {
            return Ok(Copied::Skipped(Skip::Private));
        }
        if let Some(answer) = ask_for_links() {
            let has_link = answer
                .await
                .map_err(|_| "The pasteboard never answered.".to_owned())?
                .map_err(|reason| format!("The pasteboard can't say what it holds: {reason}."))?;
            if !has_link {
                return Ok(Copied::Skipped(Skip::NoText));
            }
        }
        Ok(text())
    }
}

fn access_of(behavior: NSPasteboardAccessBehavior) -> Access {
    if behavior == NSPasteboardAccessBehavior::AlwaysDeny {
        Access::Blocked
    } else {
        Access::Allowed
    }
}

fn is_marked_private() -> bool {
    let Some(types) = NSPasteboard::generalPasteboard().types() else {
        return false;
    };
    let names: Vec<String> = types.iter().map(|kind| kind.to_string()).collect();
    guard::is_private(names.iter().map(String::as_str))
}

/// The text, after a link was detected. `None` here means the person
/// refused the paste alert, or the content changed meanwhile.
fn text() -> Copied {
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: the constant is the system's own and lives as long as the process.
    let Some(text) = board.stringForType(unsafe { NSPasteboardTypeString }) else {
        return Copied::Skipped(Skip::Refused);
    };
    // The UTF-8 length is counted without making a copy.
    if text.len() > MAX_BYTES {
        return Copied::Skipped(Skip::TooLong);
    }
    Copied::Text(text.to_string())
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
        assert_eq!(access_of(NSPasteboardAccessBehavior::AlwaysDeny), Access::Blocked);
        for behavior in [
            NSPasteboardAccessBehavior::Default,
            NSPasteboardAccessBehavior::Ask,
            NSPasteboardAccessBehavior::AlwaysAllow,
        ] {
            assert_eq!(access_of(behavior), Access::Allowed);
        }
    }
}
