use bitwire_desktop::notify::activation::activation_of;
use bitwire_desktop::notify::content::{Answer, Response};

const ID: &str = "bitwire-0123456789abcdef0123456789abcdef";
const JOB: &str = "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F";

fn answer(response: Response) -> Option<Answer> {
    Some(Answer {
        id: ID.to_owned(),
        response,
        carried: None,
        given: bitwire_desktop::activation::Given::None,
    })
}

#[test]
fn an_activation_without_a_job_answers_only_the_notification_it_names() {
    assert_eq!(activation_of(&format!("{ID} default")), answer(Response::Default));
    assert_eq!(
        activation_of(&format!("{ID} download")),
        answer(Response::Action("download".to_owned()))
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
