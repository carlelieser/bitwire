//! The **Plugins** submenu: what is listed, when, and what a hostile list is cut to.

use bitwire_desktop::tray::face::{Action, Entry, Face, Link, face};
use bitwire_desktop::tray::jobs::Jobs;
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::plugins::{Group, Item, Listed, MAX_ITEMS, MAX_TEXT, submenu};

use crate::support::{NOW, lines, shown, with_plugins};

fn group(name: &str, items: &[(&str, &str)]) -> Group {
    Group {
        name: name.to_owned(),
        items: items
            .iter()
            .map(|(token, label)| Item {
                token: (*token).to_owned(),
                label: (*label).to_owned(),
            })
            .collect(),
    }
}

/// The text of each line of the submenu, "-" for separators, "x" before what can't be chosen.
fn submenu_lines(sent: Vec<Group>) -> Vec<String> {
    let Some(Entry::Submenu { entries, .. }) = submenu(&Listed::clean(sent), true) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Item { text, action: None } => format!("x {text}"),
            Entry::Item { text, .. } => text.clone(),
            Entry::Separator => "-".to_owned(),
            other => panic!("not an item: {other:?}"),
        })
        .collect()
}

fn face_of(listed: &Listed, link: Link) -> Face {
    let limits = Limits::default();
    face(&Jobs::default(), &with_plugins(link, &limits, listed), NOW)
}

fn one(label: &str) -> Vec<String> {
    submenu_lines(vec![group("Plug", &[("1.0", label)])])
}

#[test]
fn a_menu_without_plugins_is_the_menu_without_the_submenu() {
    let listed = Listed::clean(vec![group("Plug", &[("1.0", "\u{202E}\n")])]);

    let face = face_of(&listed, Link::Connected);

    assert_eq!(lines(&face), lines(&shown(&Jobs::default())));
    assert!(!lines(&face).iter().any(|line| line.starts_with("Plugins")));
}

fn two_plugins() -> Vec<Group> {
    vec![
        group(
            "GitHub",
            &[("1.0", "Check now"), ("1.1", "Show latest")],
        ),
        group("ntfy", &[("1.2", "Send a test")]),
    ]
}

#[test]
fn comes_after_the_recent_downloads() {
    let face = face_of(&Listed::clean(two_plugins()), Link::Connected);

    let at = lines(&face)
        .iter()
        .position(|line| line == "Plugins >")
        .expect("Plugins");
    assert_eq!(lines(&face)[at - 1], "Recent downloads >");
}

#[test]
fn lists_each_plugin_under_its_name() {
    assert_eq!(
        submenu_lines(two_plugins()),
        [
            "x GitHub",
            "Check now",
            "Show latest",
            "-",
            "x ntfy",
            "Send a test"
        ]
    );
}

#[test]
fn an_action_is_chosen_by_its_token() {
    let face = face_of(&Listed::clean(two_plugins()), Link::Connected);

    let Some(Entry::Submenu { entries, .. }) = face
        .menu
        .iter()
        .find(|entry| matches!(entry, Entry::Submenu { text, .. } if text == "Plugins"))
    else {
        panic!("a submenu")
    };
    assert_eq!(
        entries[1],
        Entry::Item {
            text: "Check now".into(),
            action: Some(Action::Plugin("1.0".into()))
        }
    );
}

#[test]
fn is_hidden_while_the_engine_is_away() {
    let listed = Listed::clean(vec![group("Plug", &[("1.0", "Do it")])]);
    for link in [Link::Starting, Link::Restarting, Link::Stopped] {
        let face = face_of(&listed, link);
        assert!(!lines(&face).contains(&"Plugins >".to_owned()), "{link:?}");
    }
}

#[test]
fn cleans_a_label_to_one_line_of_shown_characters() {
    let table: [(&str, &str); 9] = [
        ("\u{202E}gnp.exe\u{202C}", "gnp.exe"),
        ("a\u{2066}b\u{2069}c\u{200B}d\u{FEFF}e\u{061C}f", "abcdef"),
        ("two\nlines\r\nhere", "two lines here"),
        ("tab\tand\u{2028}separator\u{2029}x", "tab and separator x"),
        ("nul\u{0}esc\u{1b}[31mred", "nulesc[31mred"),
        ("  padded   spaces  ", "padded spaces"),
        ("Fish & Chips && more", "Fish & Chips && more"),
        ("", ""),
        ("\u{202E}\n\u{200B}  ", ""),
    ];
    for (sent, shown) in table {
        let expected = if shown.is_empty() {
            Vec::new()
        } else {
            vec!["x Plug".to_owned(), shown.to_owned()]
        };
        assert_eq!(one(sent), expected, "{sent:?}");
    }
}

#[test]
fn cuts_a_long_label_at_the_bound_with_an_ellipsis() {
    let exact = "é".repeat(MAX_TEXT);
    assert_eq!(one(&exact)[1], exact);

    let cut = one(&"é".repeat(MAX_TEXT + 1))[1].clone();
    assert_eq!(cut.chars().count(), MAX_TEXT);
    assert!(cut.ends_with('…'));
}

#[test]
fn reads_no_more_of_a_huge_label_than_it_shows() {
    let huge = format!("{}{}", "x".repeat(100 * 1024), "tail");

    let shown = one(&huge)[1].clone();

    assert_eq!(shown.chars().count(), MAX_TEXT);
    assert!(shown.ends_with('…') && !shown.contains("tail"));
}

#[test]
fn drops_what_cannot_be_chosen_or_named() {
    let sent = vec![
        group(
            "Plug",
            &[
                ("1.0", "Fine"),
                ("bad token", "Spaces"),
                ("", "Empty"),
                ("1.0", "Twice"),
                ("1.4", ""),
            ],
        ),
        group("\u{202E}", &[("1.5", "Nameless")]),
        group("Bare", &[]),
    ];

    assert_eq!(submenu_lines(sent), ["x Plug", "Fine"]);
}

#[test]
fn lists_at_most_the_bounded_number_of_actions() {
    let items: Vec<(String, String)> = (0..MAX_ITEMS + 10)
        .map(|n| (format!("1.{n}"), format!("Item {n}")))
        .collect();
    let refs: Vec<(&str, &str)> = items
        .iter()
        .map(|(token, label)| (token.as_str(), label.as_str()))
        .collect();
    let sent = vec![group("One", &refs[..20]), group("Two", &refs[20..])];

    let listed = submenu_lines(sent);

    let actions = listed.iter().filter(|line| line.starts_with("Item")).count();
    assert_eq!(actions, MAX_ITEMS);
    assert_eq!(listed.last().map(String::as_str), Some("Item 31"));
}

#[test]
fn a_token_comes_back_exactly_as_it_was_listed() {
    let listed = Listed::clean(vec![group("Plug", &[("12.34", "Go")])]);

    let Some(Entry::Submenu { entries, .. }) = submenu(&listed, true) else {
        panic!("a submenu")
    };
    assert!(entries.contains(&Entry::Item {
        text: "Go".into(),
        action: Some(Action::Plugin("12.34".into()))
    }));
}

#[test]
fn a_token_is_a_generation_and_an_index() {
    let table = [
        ("3.0", true),
        ("0.31", true),
        ("1234567890.12", true),
        ("3", false),
        ("3.", false),
        (".1", false),
        ("a.1", false),
        ("3.b", false),
        ("3.1.2", false),
        ("-3.1", false),
        ("gh/check", false),
        ("123456789012345678.1234567", false),
        ("", false),
    ];
    for (token, is_valid) in table {
        let listed = Listed::clean(vec![group("Plug", &[(token, "Go")])]);
        assert_eq!(listed.tokens() == [token], is_valid, "{token:?}");
    }
}

#[test]
fn tells_the_tokens_it_lists_in_order() {
    let sent = vec![
        group("One", &[("5.0", "A"), ("bad", "B"), ("5.1", "C"), ("5.1", "D")]),
        group("Two", &[("5.2", ""), ("5.3", "E")]),
    ];

    assert_eq!(Listed::clean(sent).tokens(), ["5.0", "5.1", "5.3"]);
}
