//! A report's stack, walked in the panic (ARCHITECTURE §12.2): resolved to
//! symbols while the panic has the process's one turn at reading them, and
//! otherwise, as on Windows always, each frame's module and offset, the
//! modules named once the walk is over.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::module::{self, Places};
use crate::report::Frame;

/// The most frames a report holds; a deeper stack keeps its innermost.
const MAX_FRAMES: usize = 128;

thread_local! {
    /// Whether this thread is walking its stack, and so holds backtrace's
    /// lock: no module is named meanwhile.
    static IS_TRACING: Cell<bool> = const { Cell::new(false) };
}

/// The process's one turn at reading symbols, given back when dropped.
/// While another holds it, a panic's report has unresolved frames, so two
/// panics at once never enter the system's symbol reader together (A-125).
#[must_use = "the turn lasts only while the value is kept"]
pub struct SymbolTurn(());

/// Whether symbols are read in a panic at all: not on Windows, where the
/// reader can fetch from a symbol server and is not safe on two threads.
const READS_SYMBOLS: bool = !cfg!(windows);

static IS_READING_SYMBOLS: AtomicBool = AtomicBool::new(false);

/// The process's turn at reading symbols; none while another holds it.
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

/// The frames of a walk, each with the base of the module it is in when
/// it is unresolved; none for a resolved frame, which has no module.
#[derive(Default)]
struct Walked {
    frames: Vec<Frame>,
    bases: Vec<Option<usize>>,
}

/// The current thread's stack, innermost first: resolved while this panic
/// has the turn at reading symbols, unresolved otherwise.
pub(crate) fn frames(places: &Places) -> Vec<Frame> {
    frames_with(|_, base| base, module::path_of, places)
}

/// [`frames`], with each unresolved frame's module base given by `base_of`
/// (from its address and the one the walk read) and each module's path by
/// `path_of`. The modules are named once the walk is over and has given
/// back backtrace's lock, once for each module (see [`module::path_of`]).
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

/// `frame`'s symbols, one for each function inlined into it.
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
        }
    }

    /// The frame at `ip` in the module at `base`, its module named later.
    fn unresolved(ip: usize, base: Option<usize>) -> Self {
        Self {
            symbol: None,
            module: None,
            offset: base.and_then(|base| offset(ip, base)),
        }
    }
}

impl Walked {
    /// The frames, each named after its module's base, asking `path_of`
    /// once for each module, however many frames are in it.
    fn named(self, mut path_of: impl FnMut(usize) -> Option<String>, places: &Places) -> Vec<Frame> {
        let Self { mut frames, bases } = self;
        let mut named: Vec<(usize, Option<String>)> = Vec::new();
        for (frame, base) in frames.iter_mut().zip(bases) {
            let Some(base) = base else {
                continue;
            };
            frame.module = match named.iter().find(|(known, _)| *known == base) {
                Some((_, name)) => name.clone(),
                None => {
                    let name = path_of(base).and_then(|path| places.name(&path));
                    named.push((base, name.clone()));
                    name
                }
            };
        }
        frames
    }
}

/// How far `ip` is past `start`: an offset, never an address.
fn offset(ip: usize, start: usize) -> Option<u64> {
    u64::try_from(ip.checked_sub(start)?).ok()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{IS_TRACING, Places, frames_with, symbol_turn};

    const OWN: usize = 0x1000;
    const HOOK: usize = 0x2000;

    /// The base of the next frame walked: every other frame in each of two
    /// modules.
    fn every_other_frame(walked: &Cell<usize>) -> Option<usize> {
        walked.set(walked.get() + 1);
        Some(if walked.get().is_multiple_of(2) { OWN } else { HOOK })
    }

    /// The path of the module at `base`: Bitwire's own, or a hook's.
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
