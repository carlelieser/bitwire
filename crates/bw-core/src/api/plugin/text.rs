//! Bounds on the strings a plugin chooses, so a hostile package cannot
//! flood a client (PLUGINS §3.2).

/// `name`.
pub const MAX_NAME_CHARS: usize = 64;
/// `description`, `publisher.name`, `license`.
pub const MAX_SHORT_TEXT_CHARS: usize = 280;
/// `homepage`.
pub const MAX_URL_CHARS: usize = 2048;
/// Each entry of a scope list: a host, a key, a program.
pub const MAX_SCOPE_ITEM_CHARS: usize = 255;
/// Entries of one scope list shown.
pub const MAX_SCOPE_ITEMS: usize = 64;

/// `text` cut to `limit` characters, with control, bidirectional, and
/// zero-width characters made spaces so a name cannot pose as another; a
/// cut ends in `…`.
pub fn bounded(text: &str, limit: usize) -> String {
    let clean = text.chars().map(|c| if is_hidden(c) { ' ' } else { c });
    if text.chars().count() <= limit {
        return clean.collect();
    }
    let mut cut: String = clean.take(limit.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// Up to [`MAX_SCOPE_ITEMS`] of `items`, each bounded.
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
    fn short_text_is_kept_and_hidden_characters_become_spaces() {
        assert_eq!(bounded("a\u{202e}b\nc\u{200b}d", 10), "a b c d");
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
