//! The tray's **Speed limit** submenu (FEATURES §5 "Tray and menu bar").

use bitwire_desktop::tray::face::{Action, Engine, Entry, Link, face};
use bitwire_desktop::tray::jobs::Jobs;
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::plugins::Listed;
use bitwire_desktop::tray::rate;
use serde_json::Value;

const MB: u64 = 1_000_000;
const TABLE: &str = include_str!("../../../ui/src/limits/rateLabels.json");

fn limits(current: Option<u64>) -> Limits {
    Limits {
        current,
        presets: vec![MB, 5 * MB, 10 * MB],
    }
}

fn submenu(limits: &Limits, link: Link) -> Vec<Entry> {
    let face = face(
        &Jobs::default(),
        &Engine {
            link,
            limits,
            plugins: &Listed::none(),
        },
        0,
    );
    face.menu
        .into_iter()
        .find_map(|entry| match entry {
            Entry::Submenu { text, entries } if text == "Speed limit" => Some(entries),
            _ => None,
        })
        .expect("a Speed limit submenu")
}

/// "x" for checked, "-" for separators, text otherwise.
fn lines(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Check {
                text,
                is_checked: true,
                ..
            } => format!("x {text}"),
            Entry::Check { text, .. } => format!("  {text}"),
            Entry::Separator => "-".into(),
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

fn actions(entries: &[Entry]) -> Vec<Option<Action>> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Check { action, .. } => Some(action.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn labels_are_written_as_the_page_writes_them() {
    let table: Value = serde_json::from_str(TABLE).expect("the table");
    for case in table["cases"].as_array().expect("cases") {
        let bytes = case[0].as_u64().expect("bytes");
        assert_eq!(rate::label(bytes), case[1].as_str().expect("label"), "{bytes}");
    }
}

#[test]
fn offers_unlimited_the_presets_and_custom() {
    let entries = submenu(&limits(None), Link::Connected);

    assert_eq!(
        lines(&entries),
        [
            "x Unlimited",
            "  1 MB/s",
            "  5 MB/s",
            "  10 MB/s",
            "-",
            "  Custom…"
        ]
    );
}

#[test]
fn checks_the_preset_in_effect() {
    let entries = submenu(&limits(Some(5 * MB)), Link::Connected);

    assert_eq!(
        lines(&entries),
        [
            "  Unlimited",
            "  1 MB/s",
            "x 5 MB/s",
            "  10 MB/s",
            "-",
            "  Custom…"
        ]
    );
}

#[test]
fn checks_custom_for_a_limit_that_is_no_preset() {
    let entries = submenu(&limits(Some(3 * MB)), Link::Connected);

    assert_eq!(
        lines(&entries),
        [
            "  Unlimited",
            "  1 MB/s",
            "  5 MB/s",
            "  10 MB/s",
            "-",
            "x Custom…"
        ]
    );
}

#[test]
fn follows_the_presets_the_engine_keeps() {
    let changed = Limits {
        current: Some(2 * MB),
        presets: vec![750_000, 2 * MB],
    };

    assert_eq!(
        lines(&submenu(&changed, Link::Connected)),
        ["  Unlimited", "  750 KB/s", "x 2 MB/s", "-", "  Custom…"]
    );
}

#[test]
fn choosing_an_item_asks_for_its_limit() {
    let entries = submenu(&limits(None), Link::Connected);

    assert_eq!(
        actions(&entries),
        [
            Some(Action::SetLimit(None)),
            Some(Action::SetLimit(Some(MB))),
            Some(Action::SetLimit(Some(5 * MB))),
            Some(Action::SetLimit(Some(10 * MB))),
            Some(Action::CustomLimit),
        ]
    );
}

#[test]
fn offers_nothing_to_choose_while_the_engine_is_away() {
    for link in [Link::Starting, Link::Restarting, Link::Stopped] {
        let entries = submenu(&limits(None), link);

        assert!(actions(&entries).iter().all(Option::is_none), "{link:?}");
    }
}

fn notification(method: &str, params: Value) -> bw_core::api::Request {
    serde_json::from_value(serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }))
        .expect("a notification")
}

#[test]
fn takes_the_limit_in_effect_from_engine_limits_and_keeps_the_presets() {
    let mut seen = limits(None);

    let set = seen.apply(&notification(
        "engine.limits",
        serde_json::json!({ "seq": 1, "download": 7 * MB }),
    ));
    let lifted = seen.apply(&notification("engine.limits", serde_json::json!({ "seq": 2 })));

    assert_eq!((set, lifted), (true, true));
    assert_eq!(seen, limits(None));
}

#[test]
fn ignores_notifications_of_other_things() {
    let mut seen = limits(Some(5 * MB));

    assert!(!seen.apply(&notification("job.added", serde_json::json!({ "seq": 1 }))));
}
