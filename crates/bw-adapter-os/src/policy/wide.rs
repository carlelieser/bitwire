//! The wide text the registry holds, read strictly: text that is not
//! Unicode is refused, never replaced.

use std::string::FromUtf16Error;

pub(crate) fn multi_string(wide: &[u16]) -> Result<Vec<String>, FromUtf16Error> {
    let end = wide
        .iter()
        .rposition(|unit| *unit != 0)
        .map_or(0, |last| last + 1);
    let Some(items) = wide.get(..end).filter(|items| !items.is_empty()) else {
        return Ok(Vec::new());
    };
    items.split(|unit| *unit == 0).map(String::from_utf16).collect()
}

pub(crate) fn name(wide: &[u16]) -> Result<String, FromUtf16Error> {
    String::from_utf16(wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONE_SURROGATE: u16 = 0xD800;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn stored(items: &[&str]) -> Vec<u16> {
        let mut data: Vec<u16> = items
            .iter()
            .flat_map(|item| wide(item).into_iter().chain([0]))
            .collect();
        data.push(0);
        data
    }

    #[test]
    fn a_list_item_with_a_lone_surrogate_is_refused_not_replaced() {
        let mut data = wide("iso");
        data.push(0);
        data.extend(wide("zi"));
        data.push(LONE_SURROGATE);
        data.extend([0, 0]);

        assert!(multi_string(&data).is_err(), "{:?}", multi_string(&data));
    }

    #[test]
    fn a_list_reads_back_exactly_as_stored() {
        let items = ["C:\\Downloads", "zip", "ünïcödé 📦"];

        assert_eq!(multi_string(&stored(&items)).expect("decoded"), items);
    }

    #[test]
    fn an_empty_list_reads_as_no_items_however_it_ends() {
        let empty: [&str; 0] = [];

        assert_eq!(multi_string(&stored(&empty)).expect("decoded"), empty);
        assert_eq!(multi_string(&[0, 0]).expect("decoded"), empty);
        assert_eq!(multi_string(&[]).expect("decoded"), empty);
    }

    #[test]
    fn a_name_with_a_lone_surrogate_is_refused_not_replaced() {
        let mut data = wide("connections.per_job");
        data.push(LONE_SURROGATE);

        assert!(name(&data).is_err(), "{:?}", name(&data));
    }

    #[test]
    fn a_name_in_unicode_reads_back_exactly() {
        assert_eq!(
            name(&wide("Connections.Per_Job")).expect("decoded"),
            "Connections.Per_Job"
        );
    }
}
