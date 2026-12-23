//! `wit/bitwire-plugin.wit` is PLUGINS §6's package less the interfaces
//! this release defers, so the file and the spec cannot drift apart.

use bw_plugin_host::wit::{API_VERSION, DEFERRED_INTERFACES};

const SPEC: &str = include_str!("../../../../docs/PLUGINS.md");
const WIT: &str = include_str!("../../../../wit/bitwire-plugin.wit");

/// The first `wit` block after §6's heading.
fn spec_block() -> &'static str {
    let section = &SPEC[SPEC.find("## 6. WIT package").expect("§6 exists")..];
    let start = section.find("```wit\n").expect("§6 has a wit block") + "```wit\n".len();
    let length = section[start..].find("\n```").expect("the block ends");
    &section[start..start + length]
}

fn without_comments(text: &str) -> String {
    text.lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The top-level items, `package`, `interface`, and `world`, each with
/// its whitespace collapsed.
fn items(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let (mut depth, mut current) = (0_usize, String::new());
    for letter in without_comments(text).chars() {
        current.push(letter);
        match letter {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        let is_end = depth == 0 && matches!(letter, '}' | ';');
        if is_end {
            items.push(current.split_whitespace().collect::<Vec<_>>().join(" "));
            current.clear();
        }
    }
    items
}

/// Whether the item is a deferred interface or a world exporting one.
fn is_deferred(item: &str) -> bool {
    DEFERRED_INTERFACES.iter().any(|name| {
        let is_interface = item.starts_with(&format!("interface {name} "));
        let is_world = item.starts_with("world ") && item.contains(&format!("export {name};"));
        is_interface || is_world
    })
}

fn released(item: String) -> String {
    let package = item.replace(
        "package bitwire:plugin@1.0.0;",
        &format!("package bitwire:plugin@{API_VERSION};"),
    );
    DEFERRED_INTERFACES.iter().fold(package, |item, name| {
        item.replace(&format!(" import {name};"), "")
    })
}

#[test]
fn the_wit_file_is_the_spec_less_the_deferred_interfaces() {
    let expected: Vec<String> = items(spec_block())
        .into_iter()
        .filter(|item| !is_deferred(item))
        .map(released)
        .collect();
    let found = items(WIT);
    assert_eq!(found.len(), expected.len(), "item counts differ");
    for (found, expected) in found.iter().zip(&expected) {
        assert_eq!(found, expected);
    }
}

#[test]
fn the_spec_names_the_deferred_interfaces() {
    let after = &SPEC[SPEC
        .find("the package below less the")
        .expect("§6 names what it defers")..];
    let list = &after[..after.find(" interfaces").expect("the list ends")];
    let named: Vec<&str> = list.split('`').skip(1).step_by(2).collect();
    assert_eq!(named, DEFERRED_INTERFACES);
}
