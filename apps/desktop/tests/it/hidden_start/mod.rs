//! A start with or without `--hidden` (ARCHITECTURE §10.1), on Tauri's mock
//! runtime with a fake activator and a manual clock: a normal start shows
//! the main window once its page has loaded, or after 10 s without that; a
//! hidden start leaves it hidden where a tray icon can bring it back and
//! shows it where none can; the first showing carries the start's token and
//! asks for no attention; a request before it shows the window once; and a
//! hidden second start neither raises the window nor passes `--hidden` on.

mod arguments;
mod early;
mod showing;
mod waiting;

use std::sync::Arc;

use bitwire_desktop::FirstAppearance;
use bitwire_desktop::activation::Given;
use bitwire_desktop::add;
use bitwire_desktop::launch::HIDDEN;
use bw_core::ports::ClockPort;
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use crate::activation::fakes::{FakeActivator, START, Told, app_on, arguments};
use crate::clock::ManualClock;

/// An app this start runs, with its main window created and not yet shown.
struct Started {
    activator: Arc<FakeActivator>,
    clock: Arc<ManualClock>,
    app: App<MockRuntime>,
}

impl Started {
    fn first(&self) -> tauri::State<'_, FirstAppearance> {
        self.app.state::<FirstAppearance>()
    }

    /// How many times the main window was raised since last asked.
    fn raises(&self) -> usize {
        let told = self.activator.told();
        told.iter()
            .filter(|told| matches!(told, Told::Presented { .. }))
            .count()
    }
}

/// A start, `--hidden` or not, given `given`.
fn start(is_hidden: bool, given: Given) -> Started {
    let (activator, clock) = (Arc::new(FakeActivator::default()), Arc::new(ManualClock::new()));
    let app = app_on(&activator, &clock);
    let argv = if is_hidden {
        arguments(&[START, HIDDEN])
    } else {
        arguments(&[START])
    };
    let timer: Arc<dyn ClockPort> = Arc::clone(&clock) as _;
    app.manage(FirstAppearance::for_start(&argv, given, timer));
    app.manage(add::Pending::default());
    Started {
        activator,
        clock,
        app,
    }
}

fn normal() -> Started {
    start(false, Given::None)
}

fn hidden() -> Started {
    start(true, Given::None)
}
