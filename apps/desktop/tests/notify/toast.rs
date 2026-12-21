use std::time::Duration;

use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::notify::content::{Answer, Content, Effect, Kind, Notification, Response};
use bitwire_desktop::notify::toast::{
    Dismissal, JOBS_GROUP, RUN_GROUP, activation_of, group_of, response_of, windows_ticks, xml_of,
};
use bitwire_desktop::notify::wording::{copied_links, failed, finished};
use bw_core::api::job::JobView;

use crate::job;

const ID: &str = "bitwire-0123456789abcdef0123456789abcdef";
const JOB: &str = "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F";

fn shown(kind: Kind, content: Content) -> Notification {
    Notification {
        id: ID.to_owned(),
        kind,
        content,
    }
}

/// A job as the engine names it.
fn engine_job(name: &str, state: &str) -> JobView {
    JobView {
        id: JOB.to_owned(),
        ..job(name, state)
    }
}

fn link() -> CopiedLink {
    CopiedLink {
        url: "https://a.example/disk.iso".to_owned(),
        filename: "disk.iso".to_owned(),
        host: "a.example".to_owned(),
    }
}

fn answer(response: Response, carried: Option<Effect>) -> Option<Answer> {
    Some(Answer {
        id: ID.to_owned(),
        response,
        carried,
    })
}

fn button(id: &str) -> Response {
    Response::Action(id.to_owned())
}

#[test]
fn a_jobs_toast_carries_its_job_on_itself_and_on_each_button() {
    let xml = xml_of(&shown(
        Kind::Finished,
        finished(&engine_job("disk.iso", "complete")),
    ));

    assert_eq!(
        xml,
        format!(
            concat!(
                r#"<toast launch="{id} default show {job}" activationType="foreground"><visual><binding template="ToastGeneric">"#,
                r#"<text>disk.iso finished</text></binding></visual><actions>"#,
                r#"<action content="Open" arguments="{id} open open {job}" activationType="foreground"/>"#,
                r#"<action content="Reveal" arguments="{id} reveal reveal {job}" activationType="foreground"/>"#,
                "</actions></toast>"
            ),
            id = ID,
            job = JOB
        )
    );
}

#[test]
fn a_clipboard_offer_carries_nothing_but_its_id_since_only_its_run_holds_the_links() {
    let xml = xml_of(&shown(Kind::Clipboard, copied_links(&[link()])));

    assert!(xml.contains(&format!(r#"launch="{ID} default""#)), "{xml}");
    assert!(xml.contains(&format!(r#"arguments="{ID} download""#)), "{xml}");
}

#[test]
fn jobs_toasts_stay_for_a_later_run_and_the_others_go_with_theirs() {
    assert_eq!(group_of(Kind::Finished), JOBS_GROUP);
    assert_eq!(group_of(Kind::Failed), JOBS_GROUP);
    assert_eq!(group_of(Kind::Added), RUN_GROUP);
    assert_eq!(group_of(Kind::Clipboard), RUN_GROUP);
}

#[test]
fn text_that_looks_like_markup_shows_as_written() {
    let xml = xml_of(&shown(Kind::Failed, failed(&job("<a & \"b\">.iso", "failed"))));

    assert!(xml.contains("<text>&lt;a &amp; &quot;b&quot;&gt;.iso failed</text><text>Failed</text>"));
}

#[test]
fn characters_xml_cannot_hold_are_left_out_and_tabs_and_line_breaks_kept() {
    let name = "a\u{0}\u{1}\u{8}\u{1F}\u{FFFE}\u{FFFF}\tb\n\rc.iso";

    let xml = xml_of(&shown(Kind::Failed, failed(&job(name, "failed"))));

    assert!(xml.contains("<text>a\tb\n\rc.iso failed</text>"), "{xml}");
}

#[test]
fn every_part_of_a_toast_comes_back_as_itself_with_what_it_does() {
    let content = finished(&engine_job("disk.iso", "complete"));
    let xml = xml_of(&shown(Kind::Finished, content.clone()));
    let arguments = |part: &str, verb: &str| format!("{ID} {part} {verb} {JOB}");

    assert!(xml.contains(&arguments("default", "show")));
    assert_eq!(
        activation_of(&arguments("default", "show")),
        answer(Response::Default, Some(content.effect.clone()))
    );
    for action in &content.actions {
        let carried = arguments(action.id, action.id);
        assert!(xml.contains(&format!(r#"arguments="{carried}""#)));
        assert_eq!(
            activation_of(&carried),
            answer(button(action.id), Some(action.effect.clone()))
        );
    }
}

#[test]
fn an_activation_without_a_job_answers_only_the_notification_it_names() {
    assert_eq!(
        activation_of(&format!("{ID} default")),
        answer(Response::Default, None)
    );
    assert_eq!(
        activation_of(&format!("{ID} download")),
        answer(button("download"), None)
    );
}

#[test]
fn arguments_not_exactly_in_bitwires_form_are_ignored() {
    let refused = [
        String::new(),
        ID.to_owned(),
        "bitwire-3 open".to_owned(),
        format!("{} open", ID.to_uppercase()),
        format!("{ID}0 open"),
        format!("{ID}  open"),
        format!("{ID} open "),
        format!("{ID} Open"),
        format!("{ID} op3n"),
        format!("{ID} abcdefghijklmnopq"),
        format!("{ID} open run {JOB}"),
        format!("{ID} open open"),
        format!("{ID} open open {JOB} more"),
        format!("{ID} open open id-disk.iso"),
        format!("{ID} open open {}", JOB.to_lowercase()),
        format!("{ID}\topen"),
    ];

    for arguments in refused {
        assert_eq!(activation_of(&arguments), None, "{arguments:?}");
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
