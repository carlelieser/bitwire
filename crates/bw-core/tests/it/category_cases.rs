//! Which category a file is in (FEATURES F-3.3), for the cases in
//! `api/category-cases.json`, which the UI's tests run too.

use bw_core::category::{Categories, Category};
use bw_core::filename::sanitize;
use serde::Deserialize;

const CASES: &str = include_str!("../../../../api/category-cases.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Case {
    about: String,
    name: String,
    media_type: Option<String>,
    #[serde(default)]
    user_categories: Vec<Listed>,
    expected: String,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    name: String,
    extensions: Vec<String>,
}

fn categories(listed: Vec<Listed>) -> Categories {
    let user = listed
        .into_iter()
        .map(|listed| Category {
            id: listed.id,
            name: listed.name,
            extensions: listed.extensions,
            folder: None,
        })
        .collect();
    Categories {
        user,
        ..Categories::default()
    }
}

#[test]
fn every_shared_case_is_sorted_as_listed() {
    let cases: Vec<Case> = serde_json::from_str(CASES).expect("the file lists cases");
    assert!(!cases.is_empty());

    for case in cases {
        let categories = categories(case.user_categories);
        let saved_as = sanitize(&case.name);
        let assigned = categories.assign(&saved_as, case.media_type.as_deref());

        assert_eq!(
            assigned, case.expected,
            "{}: {:?} {:?}",
            case.about, case.name, case.media_type
        );
    }
}
