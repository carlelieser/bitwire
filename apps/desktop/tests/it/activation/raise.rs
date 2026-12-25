//! Raising a window: with a token, without one (asking for attention
//! anew), and the check 500 ms after a token raise.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bitwire_desktop::activation::{Activation, Activator, FOCUS_PATIENCE, Trigger, with_token};
use bitwire_desktop::{on_second_start, on_window_event, run_setup_again, settings_window};
use tauri::test::MockRuntime;
use tauri::{Listener, Manager, WindowEvent};

use super::fakes::{FakeActivator, START, Told, app, app_on, arguments, asked_anew, attention, presented};
use crate::clock::ManualClock;

#[test]
fn a_second_start_without_a_token_asks_for_attention() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));

    let [cleared, set] = asked_anew("main");
    assert_eq!(activator.told(), [presented("main", None), cleared, set]);
}

#[test]
fn each_raise_without_a_token_asks_again_so_the_desktop_announces_it_again() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));
    on_second_start(app.handle(), arguments(&[START]));

    let [cleared, set] = asked_anew("main");
    let [cleared_again, set_again] = asked_anew("main");
    assert_eq!(
        activator.told(),
        [
            presented("main", None),
            cleared,
            set,
            presented("main", None),
            cleared_again,
            set_again
        ]
    );
}

#[test]
fn a_window_that_has_focus_asks_for_no_attention() {
    let activator = Arc::new(FakeActivator {
        is_active: AtomicBool::new(true),
        ..FakeActivator::default()
    });
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));

    assert_eq!(activator.told(), [presented("main", None)]);
}

#[test]
fn a_token_raise_the_window_has_not_answered_with_focus_by_500_ms_asks_for_attention() {
    let activator = Arc::new(FakeActivator::default());
    let clock = Arc::new(ManualClock::new());
    let app = app_on(&activator, &clock);
    on_second_start(
        app.handle(),
        with_token(arguments(&[START]), Some("launcher-token")),
    );
    let raised = activator.told();
    let mut waits = Vec::new();

    let activations = app.state::<Activator<MockRuntime>>();
    tauri::async_runtime::block_on(clock.run(activations.settled(), |wake| waits.push(wake)));

    assert_eq!(raised, [presented("main", Some("launcher-token"))]);
    assert_eq!(waits, [Duration::from_millis(500)]);
    assert_eq!(activator.told(), asked_anew("main"));
    let lines = activator.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[1],
        "info window.attention window=main trigger=second_instance reason=no_focus_after_500ms"
    );
}

#[test]
fn a_token_raise_the_window_answers_with_focus_asks_for_nothing() {
    let activator = Arc::new(FakeActivator::default());
    let clock = Arc::new(ManualClock::new());
    let app = app_on(&activator, &clock);
    let window = app.get_webview_window("main").expect("main");
    on_second_start(
        app.handle(),
        with_token(arguments(&[START]), Some("launcher-token")),
    );
    assert_eq!(activator.told(), [presented("main", Some("launcher-token"))]);

    let activations = app.state::<Activator<MockRuntime>>();
    let focus = |_wake: Duration| {
        activator.is_active.store(true, Ordering::SeqCst);
        on_window_event(&window.as_ref().window(), &WindowEvent::Focused(true));
    };
    tauri::async_runtime::block_on(clock.run(activations.settled(), focus));

    assert_eq!(activator.told(), [attention("main", false)]);
    assert_eq!(FOCUS_PATIENCE, Duration::from_millis(500));
    let lines = activator.lines();
    assert!(
        lines.iter().all(|line| line.starts_with("debug window.raise ")),
        "{lines:?}"
    );
}

#[test]
fn settings_opened_from_the_app_take_focus_as_before_and_ask_for_nothing() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let shortcut = Activation::by(Trigger::Shortcut);
    settings_window::open_at(app.handle(), None, &shortcut).expect("opened");

    settings_window::open_at(app.handle(), None, &shortcut).expect("brought forward");

    let focused = Told::Focused {
        window: settings_window::LABEL.to_owned(),
    };
    assert_eq!(activator.told(), [focused]);
}

#[test]
fn focus_ends_the_call_for_attention() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    settings_window::open(app.handle()).expect("opened");
    settings_window::open(app.handle()).expect("brought forward");
    let window = app.get_webview_window(settings_window::LABEL).expect("settings");
    let asked = activator.told();

    on_window_event(&window.as_ref().window(), &WindowEvent::Focused(true));

    let label = settings_window::LABEL;
    let [cleared, set] = asked_anew(label);
    assert_eq!(asked, [presented(label, None), cleared, set]);
    assert_eq!(activator.told(), [attention(label, false)]);
}

#[test]
fn running_setup_again_raises_the_main_window_and_tells_it_to_run_the_flow() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let main = app.get_webview_window("main").expect("main window");
    let heard = Arc::new(AtomicBool::new(false));
    let hearing = Arc::clone(&heard);
    main.listen("show-welcome", move |_| hearing.store(true, Ordering::SeqCst));

    run_setup_again(app.handle(), &Activation::by(Trigger::Menu)).expect("run setup again");

    assert_eq!(
        (activator.told(), heard.load(Ordering::SeqCst)),
        (
            vec![Told::Focused {
                window: "main".to_owned()
            }],
            true
        )
    );
}
