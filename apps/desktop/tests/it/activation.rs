//! Bringing an open window to the front (FEATURES F-5.1 *Settings*), on
//! Tauri's mock runtime with a fake activator: a second start's activation
//! token reaches the window, without one the window asks for attention until
//! it is focused, and each attempt writes one `window.raise` line.

use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::activation::{
    Activation, Activator, Observed, Parent, Trigger, WindowActivator, from_environment, second_start,
    with_token,
};
use bitwire_desktop::{Dock, on_second_start, on_window_event, settings_window};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const START: &str = "/usr/bin/bitwire-desktop";

#[derive(Debug, PartialEq, Eq)]
enum Told {
    Focused { window: String },
    Presented { window: String, token: Option<String> },
    Attention { window: String, is_wanted: bool },
}

#[derive(Default)]
struct FakeActivator {
    told: Mutex<Vec<Told>>,
    observed: Option<Observed>,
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
        Ok(())
    }

    fn set_attention(&self, window: &WebviewWindow<MockRuntime>, is_wanted: bool) -> tauri::Result<()> {
        self.tell(Told::Attention {
            window: window.label().to_owned(),
            is_wanted,
        });
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow<MockRuntime>) -> Option<Observed> {
        self.observed.clone()
    }

    fn report(&self, line: &str) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
    }
}

/// An app with its main window open, over `activator`.
fn app(activator: &Arc<FakeActivator>) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Dock::default());
    let activator: Arc<dyn WindowActivator<MockRuntime>> = Arc::clone(activator) as _;
    app.manage(Activator::new(activator));
    WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    app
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

fn arguments(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|&argument| argument.to_owned()).collect()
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
    let start = second_start(arguments(&[
        START,
        "--open",
        "--activation-token=secret-token",
        "https://a.example/one.iso",
    ]));

    assert_eq!(
        start.argv,
        arguments(&[START, "--open", "https://a.example/one.iso"])
    );
    let token = Some("secret-token".to_owned());
    assert_eq!(start.activation, Activation::new(Trigger::SecondInstance, token));
    assert!(!format!("{start:?}").contains("secret-token"));
}

#[test]
fn a_second_start_without_a_token_asks_for_attention() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START]));

    assert_eq!(
        activator.told(),
        [presented("main", None), attention("main", true)]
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
    assert_eq!(asked, [presented(label, None), attention(label, true)]);
    assert_eq!(activator.told(), [attention(label, false)]);
}

#[test]
fn each_raise_writes_one_line_with_every_field_and_never_the_token() {
    let activator = Arc::new(FakeActivator {
        observed: Some(Observed {
            urgency_hint: true,
            transient_for: Parent::Window("main".to_owned()),
        }),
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
          urgency_hint=true transient_for=main outcome=ok"
        ]
    );
    assert!(!lines.concat().contains("launcher-secret"));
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
          urgency_hint=unknown transient_for=unknown outcome=ok"
        ]
    );
}
