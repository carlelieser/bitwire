//! Reading a closed type's ways in from the lines of a source file.

use super::{CLOSED, TRAITS};

/// The closed type an `impl` line is for, if it is one, by the last
/// segment of its path, so `super::OwnPath` is `OwnPath`.
pub(super) fn implemented(line: &str) -> Option<String> {
    let head = line.split('{').next()?.trim_end();
    let target = head.rsplit(" for ").next().unwrap_or(head);
    let name = target.split_whitespace().last()?;
    let name = name.split('<').next()?.rsplit("::").next()?;
    CLOSED
        .iter()
        .any(|(closed, _)| *closed == name)
        .then(|| name.to_owned())
}

/// A closed type and the trait an `impl … for` line gives it, unless the
/// trait is one of [`TRAITS`].
pub(super) fn trait_of(line: &str) -> Option<(String, String)> {
    let name = implemented(line)?;
    let trait_name = trait_name(line)?;
    (!TRAITS.contains(&trait_name)).then(|| (name, trait_name.to_owned()))
}

/// The trait an `impl … for` line implements, without its path.
pub(super) fn trait_name(line: &str) -> Option<&str> {
    let head = line.split('{').next()?;
    let (before, _) = head.split_once(" for ")?;
    let trait_path = before.split_whitespace().last()?;
    trait_path.split('<').next()?.rsplit("::").next()
}

/// Whether a line, not indented, declares a trait.
pub(super) fn declares_trait(line: &str) -> bool {
    let rest = without_visibility(line);
    !line.starts_with(char::is_whitespace)
        && (rest.starts_with("trait ") || rest.starts_with("unsafe trait "))
}

/// The closed type a line imports under another name, as `OwnPath as
/// Logged`, which [`implemented`] would no longer know.
pub(super) fn renamed(line: &str) -> Option<&'static str> {
    CLOSED.iter().map(|(closed, _)| *closed).find(|closed| {
        let is_word_start =
            |at: usize| !line[..at].ends_with(|character: char| is_word(character) || character == '<');
        let pattern = format!("{closed} as ");
        line.match_indices(&pattern).any(|(at, _)| is_word_start(at))
    })
}

/// Whether `compact`, a signature without its spaces, takes a closed type
/// by `&mut`.
pub(super) fn takes_closed_mut(compact: &str) -> bool {
    CLOSED.iter().any(|(closed, _)| {
        let pattern = format!("mut{closed}");
        let is_word_end = |end: usize| !compact[end..].starts_with(is_word);
        compact
            .match_indices(&pattern)
            .any(|(at, found)| is_word_end(at + found.len()))
    })
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The closed type the `#[derive(…)]` or `#[cfg_attr(…)]` at `index` is
/// on, past any attributes after it, each over one line or several, and
/// past lines left empty, such as a doc comment once comments are cut.
pub(super) fn derived_onto(lines: &[&str], index: usize) -> Option<String> {
    let start = lines[index].trim_start();
    if !(start.starts_with("#[derive(") || start.starts_with("#[cfg_attr(")) {
        return None;
    }
    let mut at = index;
    let item = loop {
        at += attribute_lines(&lines[at..]);
        while lines.get(at).is_some_and(|line| line.trim().is_empty()) {
            at += 1;
        }
        let line = lines.get(at)?.trim_start();
        if !line.starts_with("#[") {
            break line;
        }
    };
    let name = item
        .strip_prefix("pub struct ")
        .or_else(|| item.strip_prefix("struct "))?;
    let name = name
        .split(|character: char| !character.is_alphanumeric())
        .next()?;
    CLOSED
        .iter()
        .any(|(closed, _)| *closed == name)
        .then(|| name.to_owned())
}

/// How many lines the attribute starting `lines` takes, to its `]`.
pub(super) fn attribute_lines(lines: &[&str]) -> usize {
    lines
        .iter()
        .position(|line| line.contains(']'))
        .map_or(lines.len(), |last| last + 1)
}

/// The attribute starting `lines`, its lines joined.
pub(super) fn attribute(lines: &[&str]) -> String {
    lines[..attribute_lines(lines)].join(" ")
}

/// The traits each `derive(…)` of an attribute names, without their paths.
pub(super) fn derives(attribute: &str) -> impl Iterator<Item = &str> {
    let insides = attribute.split("derive(").skip(1);
    insides
        .flat_map(|inside| inside.split(')').next().unwrap_or_default().split(','))
        .map(|name| name.trim().rsplit("::").next().unwrap_or_default())
        .filter(|name| !name.is_empty())
}

/// The name of the function a line declares public: `pub` or `pub(…)`.
pub(super) fn public_fn(line: &str) -> Option<&str> {
    line.trim_start()
        .starts_with("pub")
        .then(|| declared_fn(line))
        .flatten()
}

/// The name of the function a line declares, public or not.
pub(super) fn declared_fn(line: &str) -> Option<&str> {
    let rest = without_visibility(line.trim_start());
    let rest = rest.strip_prefix("const ").unwrap_or(rest);
    let rest = rest.strip_prefix("async ").unwrap_or(rest);
    let name = rest.strip_prefix("fn ")?;
    name.split(|character: char| !is_word(character)).next()
}

/// `code` past a leading `pub` or `pub(…)`.
fn without_visibility(code: &str) -> &str {
    let Some(rest) = code.strip_prefix("pub") else {
        return code;
    };
    let rest = match rest.strip_prefix('(') {
        Some(inside) => inside.split_once(')').map_or(rest, |(_, after)| after),
        None => rest,
    };
    rest.trim_start()
}

/// The signature starting at `lines[0]`, up to its body.
pub(super) fn signature(lines: &[&str]) -> String {
    let mut signature = String::new();
    for line in lines {
        signature.push_str(line);
        signature.push(' ');
        if line.contains('{') || line.trim_end().ends_with(';') {
            break;
        }
    }
    signature.split('{').next().unwrap_or_default().to_owned()
}

/// What `signature` returns.
pub(super) fn returned(signature: &str) -> String {
    let head = signature.split(" where ").next().unwrap_or_default();
    head.split_once("->")
        .map_or(String::new(), |(_, returned)| returned.trim().to_owned())
}

/// `returned` hands back a closed type of its own, or one that lives for
/// ever, not a reference to one it borrows.
pub(super) fn returns_closed(returned: &str, within: &str) -> bool {
    if returned.starts_with('&') && !returned.starts_with("&'static") {
        return false;
    }
    let names = returned.split(|character: char| !is_word(character));
    names.into_iter().any(|name| {
        let is_closed_self = name == "Self" && !within.is_empty();
        is_closed_self || CLOSED.iter().any(|(closed, _)| *closed == name)
    })
}
