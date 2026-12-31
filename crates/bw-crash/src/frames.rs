//! Symbols are resolved only while the panic holds the process's one turn
//! at reading them; otherwise, and always on Windows, frames are a module
//! and an offset.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::module::Places;
use crate::report::Frame;

/// A deeper stack keeps its innermost frames.
const MAX_FRAMES: usize = 128;

thread_local! {
    /// Holds backtrace's lock, so no module is named meanwhile.
    static IS_TRACING: Cell<bool> = const { Cell::new(false) };
}

/// Two panics at once never enter the system's symbol reader together.
#[must_use = "the turn lasts only while the value is kept"]
pub struct SymbolTurn(());

/// Whether symbols are read in a panic at all: not on Windows, where the
/// reader can fetch from a symbol server and is not safe on two threads.
const READS_SYMBOLS: bool = !cfg!(windows);

static IS_READING_SYMBOLS: AtomicBool = AtomicBool::new(false);

/// Code that reads symbols outside a panic takes it first.
pub fn symbol_turn() -> Option<SymbolTurn> {
    IS_READING_SYMBOLS
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
        .then_some(SymbolTurn(()))
}

impl Drop for SymbolTurn {
    fn drop(&mut self) {
        IS_READING_SYMBOLS.store(false, Ordering::Release);
    }
}

#[derive(Default)]
struct Walked {
    frames: Vec<Frame>,
    bases: Vec<Option<usize>>,
}

pub(crate) fn frames(places: &Places) -> Vec<Frame> {
    frames_with(
        |_, base| base,
        |base| places.path_for_base(base).map(str::to_owned),
        places,
    )
}

/// Modules are named only after the walk gives back backtrace's lock, once
/// per module.
fn frames_with(
    base_of: impl Fn(usize, Option<usize>) -> Option<usize>,
    path_of: impl FnMut(usize) -> Option<String>,
    places: &Places,
) -> Vec<Frame> {
    let turn = if READS_SYMBOLS { symbol_turn() } else { None };
    let mut walked = Walked::default();
    IS_TRACING.set(true);
    backtrace::trace(|frame| {
        if turn.is_some() {
            push_resolved(frame, &mut walked.frames);
            walked.bases.resize(walked.frames.len(), None);
        } else {
            let ip = frame.ip().addr();
            let base = base_of(ip, frame.module_base_address().map(<*mut c_void>::addr));
            walked.frames.push(Frame::unresolved(ip, base));
            walked.bases.push(base);
        }
        walked.frames.len() < MAX_FRAMES
    });
    IS_TRACING.set(false);
    drop(turn);
    walked.frames.truncate(MAX_FRAMES);
    walked.bases.truncate(MAX_FRAMES);
    walked.named(path_of, places)
}

fn push_resolved(frame: &backtrace::Frame, frames: &mut Vec<Frame>) {
    let mut is_resolved = false;
    backtrace::resolve_frame(frame, |symbol| {
        is_resolved = true;
        frames.push(Frame::of(frame.ip(), symbol));
    });
    if !is_resolved {
        frames.push(Frame::default());
    }
}

impl Frame {
    fn of(ip: *mut c_void, symbol: &backtrace::Symbol) -> Self {
        Self {
            symbol: symbol.name().map(|name| format!("{name:#}")),
            module: None,
            offset: symbol.addr().and_then(|start| offset(ip.addr(), start.addr())),
            address: None,
            module_path: None,
        }
    }

    fn unresolved(ip: usize, base: Option<usize>) -> Self {
        Self {
            symbol: None,
            module: None,
            offset: base.and_then(|base| offset(ip, base)),
            address: u64::try_from(ip).ok(),
            module_path: None,
        }
    }
}

impl Walked {
    fn named(self, mut path_of: impl FnMut(usize) -> Option<String>, places: &Places) -> Vec<Frame> {
        let Self { mut frames, bases } = self;
        let mut named: Vec<(usize, Option<String>, Option<String>)> = Vec::new();
        for (frame, base) in frames.iter_mut().zip(bases) {
            let Some(base) = base else {
                continue;
            };
            if let Some((_, name, path)) = named.iter().find(|(known, _, _)| *known == base) {
                frame.module = name.clone();
                frame.module_path = path.clone();
                continue;
            }
            let path = path_of(base);
            let name = path.as_deref().and_then(|path| places.name(path));
            // Keep the path for a later Windows resolution; it is
            // stripped when the report is read.
            frame.module_path = path.clone();
            named.push((base, name.clone(), path));
            frame.module = name;
        }
        frames
    }
}

/// An offset, never an address.
fn offset(ip: usize, start: usize) -> Option<u64> {
    u64::try_from(ip.checked_sub(start)?).ok()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{IS_TRACING, Places, frames_with, symbol_turn};

    const OWN: usize = 0x1000;
    const HOOK: usize = 0x2000;

    fn every_other_frame(walked: &Cell<usize>) -> Option<usize> {
        walked.set(walked.get() + 1);
        Some(if walked.get().is_multiple_of(2) { OWN } else { HOOK })
    }

    fn path_in_two_modules(base: usize) -> String {
        let path = if base == OWN {
            r"C:\Bitwire\bitwired.exe"
        } else {
            r"C:\Tools\hook.dll"
        };
        path.to_owned()
    }

    #[test]
    fn modules_are_named_once_each_after_the_stack_is_walked() {
        // Held, so the walk reads no symbol, as on Windows.
        let _turn = symbol_turn();
        let places = Places::at(r"C:\Bitwire", r"C:\Windows\System32");
        let walked = Cell::new(0_usize);
        let mut asked = Vec::new();
        let mut is_named_while_walking = false;
        let path_of = |base| {
            is_named_while_walking |= IS_TRACING.get();
            asked.push(base);
            Some(path_in_two_modules(base))
        };

        let frames = frames_with(|_, _| every_other_frame(&walked), path_of, &places);

        assert!(walked.get() >= 2, "{frames:?}");
        assert!(!is_named_while_walking, "a module named under backtrace's lock");
        asked.sort_unstable();
        assert_eq!(asked, [OWN, HOOK], "each module asked once");
        let modules: Vec<Option<&str>> = frames.iter().map(|frame| frame.module.as_deref()).collect();
        assert!(
            modules.contains(&Some("bitwired.exe")) && modules.contains(&Some("other")),
            "{modules:?}"
        );
        assert!(
            modules
                .iter()
                .all(|module| matches!(module, Some("bitwired.exe" | "other"))),
            "{modules:?}"
        );
    }
}
