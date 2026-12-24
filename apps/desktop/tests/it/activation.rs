//! Bringing an open window to the front (FEATURES F-5.1 *Settings*), on
//! Tauri's mock runtime with a fake activator: a second start's activation
//! token reaches the window, without one the window asks for attention anew
//! each time until it is focused, a token raise not answered with focus asks
//! after 500 ms, and each attempt writes one `window.raise` line.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use bitwire_desktop::activation::{
    ARGUMENT, Activation, Activator, BusAddress, Environment, FOCUS_PATIENCE, Handed, Observed, PATIENCE,
    Parent, SINGLE_INSTANCE_VERSION, SessionBus, Trigger, VARIABLES, WindowActivator, bus_address,
    from_environment, hand_over_within, second_start, take_token, with_token,
};
use bitwire_desktop::tray::Tray;
use bitwire_desktop::{Dock, on_second_start, on_window_event, settings_window};
use bw_core::ports::ClockPort;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::clock::ManualClock;

const START: &str = "/usr/bin/bitwire-desktop";
const LINK: &str = "https://a.example/one.iso";

#[derive(Debug, PartialEq, Eq)]
enum Told {
    Focused { window: String },
    Presented { window: String, token: Option<String> },
    Attention { window: String, is_wanted: bool },
}

#[derive(Default)]
struct FakeActivator {
    told: Mutex<Vec<Told>>,
    /// `None` reads as the system that cannot tell.
    observed: Option<Observed>,
    is_active: AtomicBool,
    is_raise_refused: bool,
    lines: Mutex<Vec<String>>,
}

impl FakeActivator {
    fn lines(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn told(&self) -> Vec<Told> {
        std::mem::take(&mut *self.told.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn tell(&self, told: Told) {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(told);
    }
}

impl WindowActivator<MockRuntime> for FakeActivator {
    fn focus(&self, window: &WebviewWindow<MockRuntime>) -> tauri::Result<()> {
        self.tell(Told::Focused {
            window: window.label().to_owned(),
        });
        Ok(())
    }

    fn present(&self, window: &WebviewWindow<MockRuntime>, token: Option<&str>) -> tauri::Result<()> {
        self.tell(Told::Presented {
            window: window.label().to_owned(),
            token: token.map(str::to_owned),
        });
        if self.is_raise_refused {
            return Err(tauri::Error::FailedToReceiveMessage);
        }
        Ok(())
    }

    fn is_active(&self, _window: &WebviewWindow<MockRuntime>) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }

    fn set_attention(&self, window: &WebviewWindow<MockRuntime>, is_wanted: bool) -> tauri::Result<()> {
        self.tell(Told::Attention {
            window: window.label().to_owned(),
            is_wanted,
        });
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow<MockRuntime>) -> Observed {
        self.observed.clone().unwrap_or(Observed::Unknown)
    }

    fn report(&self, line: &str) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
    }
}

/// An app with its main window open, over `activator` and `clock`.
fn app_on(activator: &Arc<FakeActivator>, clock: &Arc<ManualClock>) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    app.manage(Tray::default());
    let activator: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(activator) as _;
    let clock: Arc<dyn ClockPort> = Arc::clone(clock) as _;
    app.manage(Activator::new(activator, clock));
    WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    app
}

fn app(activator: &Arc<FakeActivator>) -> App<MockRuntime> {
    app_on(activator, &Arc::new(ManualClock::new()))
}

fn presented(window: &str, token: Option<&str>) -> Told {
    Told::Presented {
        window: window.to_owned(),
        token: token.map(str::to_owned),
    }
}

fn attention(window: &str, is_wanted: bool) -> Told {
    Told::Attention {
        window: window.to_owned(),
        is_wanted,
    }
}

/// The desktop announcing a window again: the hint cleared, then set.
fn asked_anew(window: &str) -> [Told; 2] {
    [attention(window, false), attention(window, true)]
}

fn arguments(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|&argument| argument.to_owned()).collect()
}

fn token_argument(token: &str) -> String {
    format!("{ARGUMENT}{token}")
}

#[test]
fn a_second_starts_activation_token_reaches_the_main_window() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let token =
        from_environment(|name| (name == "XDG_ACTIVATION_TOKEN").then(|| "launcher-token".to_owned()));

    on_second_start(app.handle(), with_token(arguments(&[START]), token.as_deref()));

    assert_eq!(activator.told(), [presented("main", Some("launcher-token"))]);
}

#[test]
fn x11s_startup_id_stands_in_when_there_is_no_wayland_token() {
    let read = |name: &str| match name {
        "XDG_ACTIVATION_TOKEN" => Some(String::new()),
        "DESKTOP_STARTUP_ID" => Some("shell-42_TIME1234".to_owned()),
        _ => None,
    };

    assert_eq!(from_environment(read), Some("shell-42_TIME1234".to_owned()));
    assert_eq!(from_environment(|_| None), None);
}

#[test]
fn the_token_argument_is_taken_out_before_anything_reads_the_arguments() {
    let start = second_start(arguments(&[START, "--activation-token=secret-token", LINK]));

    assert_eq!(start.argv, arguments(&[START, LINK]));
    let token = Some("secret-token".to_owned());
    assert_eq!(start.activation, Activation::new(Trigger::SecondInstance, token));
    assert!(!format!("{start:?}").contains("secret-token"));
}

#[test]
fn every_other_argument_reaches_the_running_instance_unchanged_and_in_order() {
    let given = arguments(&[START, LINK, "https://a.example/two.iso", "two words"]);

    let handed_over = second_start(with_token(given.clone(), Some("launcher-token")));
    let through_the_plugin = second_start(given.clone());

    assert_eq!(handed_over.argv, given);
    assert_eq!(through_the_plugin.argv, given);
    assert_eq!(
        through_the_plugin.activation,
        Activation::by(Trigger::SecondInstance)
    );
}

#[test]
fn a_token_is_one_to_1024_printable_ascii_characters_and_anything_else_is_none() {
    let token_of = |token: &str| second_start(vec![START.to_owned(), token_argument(token)]).activation;
    let none = Activation::by(Trigger::SecondInstance);
    let longest = "t".repeat(1024);

    assert_eq!(
        token_of(&longest),
        Activation::new(Trigger::SecondInstance, Some(longest.clone()))
    );
    assert_eq!(token_of(&"t".repeat(1025)), none);
    assert_eq!(token_of(""), none);
    assert_eq!(token_of("gnome\u{7}token"), none);
    assert_eq!(token_of("gnome token"), none);
    assert_eq!(token_of("gnöme"), none);
    assert_eq!(from_environment(|_| Some("t".repeat(1025))), None);
}

/// A map standing in for the process environment.
struct FakeEnvironment(HashMap<String, String>);

impl Environment for FakeEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }

    fn remove(&mut self, name: &str) {
        self.0.remove(name);
    }
}

#[test]
fn the_token_is_taken_out_of_the_environment_the_engine_inherits() {
    let mut environment = FakeEnvironment(HashMap::from([
        ("XDG_ACTIVATION_TOKEN".to_owned(), "gnome-token".to_owned()),
        ("DESKTOP_STARTUP_ID".to_owned(), "gnome-token".to_owned()),
        ("PATH".to_owned(), "/usr/bin".to_owned()),
    ]));

    let token = take_token(&mut environment);

    assert_eq!(token, Some("gnome-token".to_owned()));
    let left: Vec<&str> = environment.0.keys().map(String::as_str).collect();
    assert_eq!(left, ["PATH"]);
    assert!(VARIABLES.iter().all(|name| environment.var(name).is_none()));
}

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
fn each_raise_writes_one_line_with_every_field_and_never_the_token() {
    let activator = Arc::new(FakeActivator {
        observed: Some(Observed::TransientFor(Parent::Window("main".to_owned()))),
        ..FakeActivator::default()
    });
    let app = app(&activator);

    on_second_start(
        app.handle(),
        with_token(arguments(&[START]), Some("launcher-secret")),
    );

    let lines = activator.lines();
    assert_eq!(
        lines,
        [
            "debug window.raise window=main trigger=second_instance token=true active=main:false \
          has_urgency_hint=false transient_for=main outcome=ok"
        ]
    );
    assert!(!lines.concat().contains("launcher-secret"));
}

#[test]
fn the_line_of_a_raise_that_asks_for_attention_says_so() {
    let activator = Arc::new(FakeActivator {
        observed: Some(Observed::TransientFor(Parent::None)),
        ..FakeActivator::default()
    });
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));

    assert_eq!(
        activator.lines(),
        [
            "debug window.raise window=main trigger=second_instance token=false active=main:false \
          has_urgency_hint=true transient_for=none outcome=ok"
        ]
    );
}

#[test]
fn a_failed_raise_says_so_and_asks_for_nothing() {
    let activator = Arc::new(FakeActivator {
        observed: Some(Observed::Failed),
        is_raise_refused: true,
        ..FakeActivator::default()
    });
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));

    assert_eq!(activator.told(), [presented("main", None)]);
    assert_eq!(
        activator.lines(),
        [
            "debug window.raise window=main trigger=second_instance token=false active=main:false \
          has_urgency_hint=false transient_for=error outcome=failed"
        ]
    );
}

#[test]
fn an_in_app_raise_writes_its_line_too() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let shortcut = Activation::by(Trigger::Shortcut);
    settings_window::open_at(app.handle(), None, &shortcut).expect("opened");

    settings_window::open_at(app.handle(), None, &shortcut).expect("brought forward");

    assert_eq!(
        activator.lines(),
        [
            "debug window.raise window=settings trigger=shortcut token=false active=main:false,settings:false \
          has_urgency_hint=false transient_for=unknown outcome=ok"
        ]
    );
}

#[test]
fn the_app_menus_settings_item_is_the_menu_trigger() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    assert!(!settings_window::on_app_menu(
        app.handle(),
        settings_window::LABEL
    ));
    assert!(settings_window::on_app_menu(
        app.handle(),
        settings_window::APP_MENU_ITEM
    ));

    assert!(settings_window::on_app_menu(
        app.handle(),
        settings_window::APP_MENU_ITEM
    ));

    let lines = activator.lines();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains(" trigger=menu "), "{lines:?}");
}

#[test]
fn the_hand_over_calls_the_plugins_name_and_path() {
    let address = |name: &str, path: &str| BusAddress {
        name: name.to_owned(),
        path: path.to_owned(),
    };

    assert_eq!(
        bus_address("io.github.carlelieser.bitwire"),
        address(
            "io.github.carlelieser.bitwire.SingleInstance",
            "/io/github/carlelieser/bitwire/SingleInstance"
        )
    );
    assert_eq!(
        bus_address("app.my-tool"),
        address("app.my-tool.SingleInstance", "/app/my_tool/SingleInstance")
    );
}

/// A running instance that answers on `clock` after `delay`.
struct SlowInstance {
    clock: Arc<ManualClock>,
    delay: Duration,
}

#[async_trait]
impl SessionBus for SlowInstance {
    async fn execute_callback(&self, _handed: Handed) -> Result<(), String> {
        self.clock.sleep(self.delay).await;
        Ok(())
    }
}

fn handed() -> Handed {
    Handed {
        address: bus_address("io.github.carlelieser.bitwire"),
        argv: with_token(arguments(&[START]), Some("launcher-token")),
        cwd: "/".to_owned(),
    }
}

/// Whether the hand-over to an instance answering after `delay` went
/// through, and when the clock moved.
fn hand_over_to_one_answering_after(delay: Duration) -> (bool, Vec<Duration>) {
    let clock = Arc::new(ManualClock::new());
    let bus = SlowInstance {
        clock: Arc::clone(&clock),
        delay,
    };
    let mut waits = Vec::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let work = hand_over_within(&bus, clock.as_ref(), handed());
    let is_taken = runtime.block_on(clock.run(work, |wake| waits.push(wake)));
    (is_taken, waits)
}

#[test]
fn a_hand_over_not_answered_in_2_s_gives_way_to_the_plugins_call() {
    assert_eq!(
        hand_over_to_one_answering_after(Duration::from_secs(3)),
        (false, vec![Duration::from_secs(2)])
    );
    assert_eq!(PATIENCE, Duration::from_secs(2));
}

#[test]
fn a_hand_over_answered_in_time_is_taken() {
    assert_eq!(
        hand_over_to_one_answering_after(Duration::from_secs(1)),
        (true, vec![Duration::from_secs(1)])
    );
}

#[test]
fn the_hand_over_matches_the_locked_single_instance_plugin() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
        .expect("Cargo.lock");
    let entry = lock
        .split("[[package]]")
        .find(|entry| entry.contains("name = \"tauri-plugin-single-instance\"\n"))
        .expect("the plugin in the lock file");
    let version = entry
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'));

    assert_eq!(
        version,
        Some(SINGLE_INSTANCE_VERSION),
        "activation::hand_over copies the single-instance plugin's D-Bus name, path, interface and method \
         (src/platform_impl/linux.rs); recheck them against the locked version, then change SINGLE_INSTANCE_VERSION"
    );
}
