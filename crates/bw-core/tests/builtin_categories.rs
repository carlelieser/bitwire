//! The built-in categories (FEATURES F-3.3) are the table
//! `api/builtin-categories.json` lists, which clients read too.

use bw_core::category::{Categories, builtin_defaults, builtin_media_types};
use serde::Deserialize;

const TABLE: &str = include_str!("../../../api/builtin-categories.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Listed {
    id: String,
    name: String,
    extensions: Vec<String>,
    media_types: Vec<String>,
}

fn listed() -> Vec<Listed> {
    serde_json::from_str(TABLE).expect("the table lists categories")
}

#[test]
fn the_engines_built_in_categories_are_the_listed_table() {
    let engine: Vec<(String, String, Vec<String>, Vec<String>)> = builtin_defaults()
        .into_iter()
        .map(|category| {
            let media_types = builtin_media_types(&category.id)
                .iter()
                .map(|&media_type| media_type.to_owned())
                .collect();
            (category.id, category.name, category.extensions, media_types)
        })
        .collect();
    let table: Vec<_> = listed()
        .into_iter()
        .map(|listed| (listed.id, listed.name, listed.extensions, listed.media_types))
        .collect();

    assert_eq!(engine, table);
}

#[test]
fn types_servers_send_for_any_file_sort_nothing() {
    let categories = Categories::default();
    let cases = [
        ("download", Some("text/plain")),
        ("library", Some("application/java-archive")),
        ("slides.key", None),
    ];

    for (name, media_type) in cases {
        assert_eq!(
            categories.assign(name, media_type),
            "other",
            "{name} {media_type:?}"
        );
    }
}

#[test]
fn each_listed_media_type_sorts_a_name_without_an_extension() {
    let categories = Categories::default();
    for listed in listed() {
        for media_type in &listed.media_types {
            let concrete = media_type.replace('*', "example");
            assert_eq!(
                categories.assign("download", Some(&concrete)),
                listed.id,
                "{media_type}"
            );
        }
    }
}
