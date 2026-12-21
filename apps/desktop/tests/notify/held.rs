use bitwire_desktop::notify::content::Effect;
use bitwire_desktop::notify::held::BeforeEngine;

fn open(id: &str) -> Effect {
    Effect::OpenJob { id: id.to_owned() }
}

#[test]
fn what_asks_the_engine_waits_until_the_run_first_connects() {
    let mut gate = BeforeEngine::default();
    let reveal = Effect::RevealJob { id: "b".to_owned() };

    assert_eq!(gate.pass(open("a")), None);
    assert_eq!(gate.pass(reveal.clone()), None);

    assert_eq!(gate.connected(), [open("a"), reveal]);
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

    assert_eq!(gate.pass(show.clone()), Some(show));
    assert_eq!(gate.pass(add.clone()), Some(add));
    assert_eq!(gate.connected(), []);
}

#[test]
fn once_connected_nothing_waits_even_after_the_engine_left() {
    let mut gate = BeforeEngine::default();
    assert_eq!(gate.connected(), []);

    assert_eq!(gate.pass(open("a")), Some(open("a")));
    assert_eq!(gate.connected(), []);
}
