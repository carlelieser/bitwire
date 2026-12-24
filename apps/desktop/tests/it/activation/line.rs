//! The `window.raise` line each attempt writes.

use std::sync::Arc;

use bitwire_desktop::activation::{Activation, Observed, Parent, Trigger, with_token};
use bitwire_desktop::{on_second_start, settings_window};

use super::fakes::{FakeActivator, START, app, arguments, asked_anew, presented};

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
fn a_token_given_and_refused_says_rejected_never_its_value_and_asks_for_attention() {
    for refused in ["tab\tbetween", "delete\u{7f}after"] {
        let activator = Arc::new(FakeActivator::default());
        let app = app(&activator);

        on_second_start(app.handle(), with_token(arguments(&[START]), Some(refused)));

        let lines = activator.lines();
        assert_eq!(lines.len(), 1, "{refused:?}");
        assert!(lines[0].contains(" token=rejected "), "{lines:?}");
        assert!(!lines[0].contains(refused), "{lines:?}");
        let [cleared, set] = asked_anew("main");
        assert_eq!(activator.told(), [presented("main", None), cleared, set]);
    }
}

#[test]
fn an_empty_token_argument_is_none_given() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), with_token(arguments(&[START]), Some("")));

    let lines = activator.lines();
    assert!(lines[0].contains(" token=false "), "{lines:?}");
}
