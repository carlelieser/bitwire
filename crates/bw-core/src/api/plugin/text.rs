//! Bounds so a hostile package cannot flood a client.

pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_SHORT_TEXT_CHARS: usize = 280;
pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_SCOPE_ITEM_CHARS: usize = 255;
pub const MAX_SCOPE_ITEMS: usize = 64;

/// Drops Cc, Cf, Zl and Zp so a name cannot pose as another.
pub fn bounded(text: &str, limit: usize) -> String {
    crate::text::shown_within(text, limit)
}

pub fn bounded_list<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    items
        .into_iter()
        .take(MAX_SCOPE_ITEMS)
        .map(|item| bounded(item, MAX_SCOPE_ITEM_CHARS))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_kept_and_unshown_characters_are_left_out() {
        assert_eq!(bounded(" a\u{202e}b\nc\u{200b}d ", 10), "abcd");
    }

    #[test]
    fn long_text_is_cut_to_the_limit_with_an_ellipsis() {
        let cut = bounded(&"é".repeat(100), 10);

        assert_eq!(cut.chars().count(), 10);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn lists_are_capped_in_length_and_entries() {
        let long = "h".repeat(1000);
        let items = vec![long.as_str(); 100];

        let listed = bounded_list(items);

        assert_eq!(listed.len(), MAX_SCOPE_ITEMS);
        assert!(
            listed
                .iter()
                .all(|item| item.chars().count() == MAX_SCOPE_ITEM_CHARS)
        );
    }
}
