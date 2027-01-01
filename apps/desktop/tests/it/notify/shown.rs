use bitwire_desktop::notify::content::Response;
use bitwire_desktop::notify::notifier::MAX_WAITING;
use bitwire_desktop::notify::shown::{DEFAULT_ACTION, Heard, Shown, response_of};

const SERVER: &str = ":1.42";

fn heard(server_id: u32, sender: &str, response: Response) -> Heard {
    Heard {
        server_id,
        sender: sender.to_owned(),
        response,
    }
}

fn open() -> Response {
    Response::Action("open".to_owned())
}

#[test]
fn the_notification_itself_and_each_button_answer_as_themselves() {
    assert_eq!(response_of(DEFAULT_ACTION), Response::Default);
    assert_eq!(response_of("open"), open());
}

#[test]
fn an_answer_finds_bitwires_id_and_the_close_after_it_forgets_it() {
    let mut shown = Shown::default();
    shown.put(7, SERVER.to_owned(), "bitwire-1".to_owned());

    let action = shown.bitwire_id(&heard(7, SERVER, open()));
    let closed = shown.bitwire_id(&heard(7, SERVER, Response::Closed));
    let after = shown.bitwire_id(&heard(7, SERVER, Response::Default));

    assert_eq!(
        (action.as_deref(), closed.as_deref(), after),
        (Some("bitwire-1"), Some("bitwire-1"), None)
    );
}

#[test]
fn an_answer_from_another_program_on_the_bus_counts_for_nothing() {
    let mut shown = Shown::default();
    shown.put(7, SERVER.to_owned(), "bitwire-1".to_owned());

    assert_eq!(shown.bitwire_id(&heard(7, ":1.99", open())), None);
    assert_eq!(shown.bitwire_id(&heard(7, ":1.99", Response::Closed)), None);
    assert_eq!(
        shown.bitwire_id(&heard(7, SERVER, open())).as_deref(),
        Some("bitwire-1")
    );
}

#[test]
fn an_activation_token_is_taken_once_and_only_for_its_sender() {
    use bitwire_desktop::activation::Given;
    let mut shown = Shown::default();
    shown.put(7, SERVER.to_owned(), "bitwire-1".to_owned());

    shown.remember_token(7, ":1.99".to_owned(), Given::Token("other".to_owned()));
    assert_eq!(shown.take_token(7, SERVER), Given::None);
    shown.remember_token(7, SERVER.to_owned(), Given::Token("secret".to_owned()));
    assert_eq!(shown.take_token(7, SERVER), Given::Token("secret".to_owned()));
    assert_eq!(shown.take_token(7, SERVER), Given::None);
}

#[test]
fn only_as_many_as_the_notifier_remembers_are_kept() {
    let mut shown = Shown::default();
    for server_id in 0..=u32::try_from(MAX_WAITING).expect("fits") {
        shown.put(server_id, SERVER.to_owned(), format!("bitwire-{server_id}"));
    }

    assert_eq!(shown.bitwire_id(&heard(0, SERVER, Response::Default)), None);
    assert_eq!(
        shown.bitwire_id(&heard(1, SERVER, Response::Default)).as_deref(),
        Some("bitwire-1")
    );
}

#[test]
fn each_notification_still_shown_is_named_with_the_server_that_showed_it_once() {
    let mut shown = Shown::default();
    shown.put(7, SERVER.to_owned(), "bitwire-1".to_owned());
    shown.put(8, ":1.43".to_owned(), "bitwire-2".to_owned());
    shown.put(9, SERVER.to_owned(), "bitwire-3".to_owned());
    shown.bitwire_id(&heard(9, SERVER, Response::Closed));

    assert_eq!(
        shown.take_all(),
        [(7, SERVER.to_owned()), (8, ":1.43".to_owned())]
    );
    assert_eq!(shown.take_all(), []);
}
