use bitwire_desktop::notify::content::Effect;
use bitwire_desktop::notify::held::BeforeEngine;

fn open(id: &str) -> Effect {
    Effect::OpenJob { id: id.to_owned() }
}

fn none() -> bitwire_desktop::activation::Given {
    bitwire_desktop::activation::Given::None
}

#[test]
fn what_asks_the_engine_waits_until_the_run_first_connects() {
    let mut gate = BeforeEngine::default();
    let reveal = Effect::RevealJob { id: "b".to_owned() };

    assert_eq!(gate.pass((open("a"), none())), None);
    assert_eq!(gate.pass((reveal.clone(), none())), None);

    assert_eq!(gate.connected(), [(open("a"), none()), (reveal, none())]);
}

#[test]
fn what_does_not_ask_the_engine_is_done_at_once() {
    let mut gate = BeforeEngine::default();
    let show = Effect::ShowJobs {
        ids: vec!["a".to_owned()],
    };
    let add = Effect::Add {
        text: "https://a.example/a.iso".to_owned(),
    };

    assert_eq!(gate.pass((show.clone(), none())), Some((show, none())));
    assert_eq!(gate.pass((add.clone(), none())), Some((add, none())));
    assert_eq!(gate.connected(), []);
}

#[test]
fn once_connected_nothing_waits_even_after_the_engine_left() {
    let mut gate = BeforeEngine::default();
    assert_eq!(gate.connected(), []);

    assert_eq!(gate.pass((open("a"), none())), Some((open("a"), none())));
    assert_eq!(gate.connected(), []);
}

#[test]
fn a_token_is_held_with_the_effect_it_came_with() {
    let mut gate = BeforeEngine::default();

    assert_eq!(
        gate.pass((
            open("a"),
            bitwire_desktop::activation::Given::Token("secret".to_owned())
        )),
        None
    );
    assert_eq!(
        gate.connected(),
        [(
            open("a"),
            bitwire_desktop::activation::Given::Token("secret".to_owned())
        )]
    );
}
