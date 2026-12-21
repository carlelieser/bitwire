use bitwire_desktop::clipboard::Watching;

fn iso() -> Option<Vec<String>> {
    Some(vec!["iso".to_owned()])
}

#[test]
fn the_settings_asked_for_at_the_start_are_followed_until_they_change() {
    let watching = Watching::default();

    watching.learned(iso(), watching.changes());
    assert_eq!(watching.current(), iso());

    watching.changed(None);
    assert_eq!(watching.current(), None);
}

#[test]
fn an_answer_that_comes_after_a_newer_change_is_left_out() {
    let watching = Watching::default();
    let asked_after = watching.changes();

    watching.changed(None);
    watching.learned(iso(), asked_after);

    assert_eq!(watching.current(), None);
}
