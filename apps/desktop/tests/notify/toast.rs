use std::time::Duration;

use bitwire_desktop::notify::content::{Notification, Response};
use bitwire_desktop::notify::toast::{Dismissal, activation_of, response_of, windows_ticks, xml_of};
use bitwire_desktop::notify::wording::{failed, finished};

use crate::job;

fn shown(id: &str, content: bitwire_desktop::notify::content::Content) -> Notification {
    Notification {
        id: id.to_owned(),
        content,
    }
}

#[test]
fn a_toast_names_its_notification_on_itself_and_on_each_button() {
    let xml = xml_of(&shown("bitwire-3", finished(&job("disk.iso", "complete"))));

    assert_eq!(
        xml,
        concat!(
            r#"<toast launch="bitwire-3" activationType="foreground"><visual><binding template="ToastGeneric">"#,
            r#"<text>disk.iso finished</text></binding></visual><actions>"#,
            r#"<action content="Open" arguments="bitwire-3 open" activationType="foreground"/>"#,
            r#"<action content="Reveal" arguments="bitwire-3 reveal" activationType="foreground"/>"#,
            "</actions></toast>"
        )
    );
}

#[test]
fn text_that_looks_like_markup_shows_as_written() {
    let xml = xml_of(&shown("bitwire-4", failed(&job("<a & \"b\">.iso", "failed"))));

    assert!(xml.contains("<text>&lt;a &amp; &quot;b&quot;&gt;.iso failed</text><text>Failed</text>"));
}

#[test]
fn characters_xml_cannot_hold_are_left_out_and_tabs_and_line_breaks_kept() {
    let name = "a\u{0}\u{1}\u{8}\u{1F}\u{FFFE}\u{FFFF}\tb\n\rc.iso";

    let xml = xml_of(&shown("bitwire-5", failed(&job(name, "failed"))));

    assert!(xml.contains("<text>a\tb\n\rc.iso failed</text>"), "{xml}");
}

#[test]
fn an_activation_answers_the_notification_its_arguments_name() {
    assert_eq!(
        activation_of("bitwire-3"),
        Some(("bitwire-3".to_owned(), Response::Default))
    );
    assert_eq!(
        activation_of("bitwire-3 open"),
        Some(("bitwire-3".to_owned(), Response::Action("open".to_owned())))
    );
    assert_eq!(activation_of(""), None);
}

#[test]
fn every_button_of_a_toast_comes_back_as_itself() {
    let notification = shown("bitwire-9", finished(&job("disk.iso", "complete")));

    for action in &notification.content.actions {
        let arguments = format!("bitwire-9 {}", action.id);
        assert!(xml_of(&notification).contains(&format!(r#"arguments="{arguments}""#)));
        assert_eq!(
            activation_of(&arguments),
            Some(("bitwire-9".to_owned(), Response::Action(action.id.to_owned())))
        );
    }
}

#[test]
fn a_toast_that_timed_out_can_still_be_answered_and_any_other_is_closed() {
    assert_eq!(response_of(Some(Dismissal::TimedOut)), None);
    for dismissal in [
        Some(Dismissal::UserCanceled),
        Some(Dismissal::ApplicationHidden),
        None,
    ] {
        assert_eq!(response_of(dismissal), Some(Response::Closed));
    }
}

#[test]
fn windows_counts_time_in_tenths_of_a_microsecond_from_1601() {
    assert_eq!(windows_ticks(Duration::ZERO), 116_444_736_000_000_000);
    assert_eq!(
        windows_ticks(Duration::from_secs(1)),
        116_444_736_000_000_000 + 10_000_000
    );
}
