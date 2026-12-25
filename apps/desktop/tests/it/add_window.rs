//! Which window shows the add dialog, and where a window of its own goes.

use bitwire_desktop::add::{
    Destination, Display, MainWindow, Offer, Pending, Waiting, centered, destination, display_at,
};

const OPEN: MainWindow = MainWindow {
    is_visible: true,
    is_minimized: false,
};

#[test]
fn an_open_main_window_shows_the_dialog_as_a_sheet() {
    assert_eq!(destination(Some(OPEN)), Destination::Sheet);
}

#[test]
fn a_hidden_minimized_or_missing_main_window_gets_a_window_of_its_own() {
    let hidden = MainWindow {
        is_visible: false,
        ..OPEN
    };
    let minimized = MainWindow {
        is_minimized: true,
        ..OPEN
    };

    assert_eq!(destination(Some(hidden)), Destination::Standalone);
    assert_eq!(destination(Some(minimized)), Destination::Standalone);
    assert_eq!(destination(None), Destination::Standalone);
}

#[test]
fn waiting_text_goes_to_the_window_it_was_meant_for_once() {
    let pending = Pending::default();

    pending.push(
        Destination::Standalone,
        &Offer::by_person("https://a.example/one.iso"),
    );
    pending.push(
        Destination::Standalone,
        &Offer::by_person("  https://a.example/two.iso\n"),
    );
    pending.push(
        Destination::Sheet,
        &Offer::by_person("https://a.example/three.iso"),
    );

    assert_eq!(
        pending.take(Destination::Standalone).text,
        "https://a.example/one.iso\nhttps://a.example/two.iso"
    );
    assert_eq!(pending.take(Destination::Standalone).text, "");
    assert_eq!(
        pending.take(Destination::Sheet).text,
        "https://a.example/three.iso"
    );
}

#[test]
fn blank_text_waits_for_nothing() {
    let pending = Pending::default();

    pending.push(Destination::Sheet, &Offer::by_person(" \n "));
    pending.push(Destination::Sheet, &Offer::by_person("https://a.example/one.iso"));

    assert_eq!(pending.take(Destination::Sheet).text, "https://a.example/one.iso");
}

/// A start's text always opens the dialog, so the window is told where any
/// of what waits came from one; a drop's follows the person's setting.
#[test]
fn what_waits_says_whether_a_start_offered_any_of_it() {
    let pending = Pending::default();

    pending.push(
        Destination::Sheet,
        &Offer::by_person("https://a.example/dropped.iso"),
    );
    pending.push(
        Destination::Standalone,
        &Offer::by_person("https://a.example/one.iso"),
    );
    pending.push(
        Destination::Standalone,
        &Offer::by_start("https://a.example/two.iso"),
    );
    pending.push(Destination::Sheet, &Offer::by_start(" "));

    assert_eq!(
        pending.take(Destination::Sheet),
        Waiting {
            text: "https://a.example/dropped.iso".to_owned(),
            is_from_start: false,
        }
    );
    assert_eq!(
        pending.take(Destination::Standalone),
        Waiting {
            text: "https://a.example/one.iso\nhttps://a.example/two.iso".to_owned(),
            is_from_start: true,
        }
    );
    assert_eq!(pending.take(Destination::Standalone), Waiting::default());
}

fn displays() -> [Display; 2] {
    [
        Display {
            x: 0,
            y: 0,
            width: 2880,
            height: 1800,
            scale: 2.0,
        },
        Display {
            x: 2880,
            y: -200,
            width: 1920,
            height: 1080,
            scale: 1.0,
        },
    ]
}

#[test]
fn the_display_under_the_pointer_is_the_active_one() {
    let all = displays();

    assert_eq!(display_at(&all, 100.0, 100.0), Some(&all[0]));
    assert_eq!(display_at(&all, 3000.0, -100.0), Some(&all[1]));
    assert_eq!(display_at(&all, 2880.0, 1000.0), None);
}

#[test]
fn a_window_is_centered_by_its_size_in_pixels_on_that_display() {
    let all = displays();

    assert_eq!(centered(&all[0], 640.0, 640.0), (800, 260));
    assert_eq!(centered(&all[1], 640.0, 640.0), (2880 + 640, -200 + 220));
}
