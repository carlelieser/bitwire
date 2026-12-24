use bw_core::api::settings::SETTING_KINDS;

use super::*;

#[test]
fn the_keys_are_those_the_command_line_writes_as_text() {
    let keys: Vec<_> = KEYS.iter().map(|key| (key.name, key.kind)).collect();

    assert_eq!(keys, SETTING_KINDS);
}

#[test]
fn only_the_two_category_lists_are_the_persons_data() {
    let kept: Vec<&str> = KEYS
        .iter()
        .map(|key| key.name)
        .filter(|name| is_persons_data(name))
        .collect();

    assert_eq!(kept, ["categories.builtin", "categories.user"]);
}
