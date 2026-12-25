//! The canonical form of a `job.add` row as the engine read it, whose
//! SHA-256 is stored with its key (ARCHITECTURE §9.2). The form is part of
//! the stored format: a change to it must still match fingerprints stored
//! in the old one.

use std::collections::BTreeMap;

use bw_core::add_key::{Fingerprint, folder_form};
use bw_core::api::add::AddStart;
use bw_core::plugin::{FieldPairs, PluginValues};
use bw_core::request::{Login, RequestContext};
use serde_json::{Value, json};

use super::{Facts, NewJob};

/// The fingerprint of `new`, its link already without a login, in an add
/// whose jobs begin as `start` says.
pub(super) fn of(new: &NewJob, start: AddStart) -> Fingerprint {
    let form = Value::from_iter(row_form(new, start));
    Fingerprint::of(form.to_string().as_bytes())
}

/// The fields given, sorted by name, those that are `None` left out.
fn given<'a>(fields: impl IntoIterator<Item = (&'a str, Option<Value>)>) -> BTreeMap<String, Value> {
    let given = fields.into_iter();
    given
        .filter_map(|(name, value)| Some((name.to_owned(), value?)))
        .collect()
}

/// The row's fields, sorted by name, those it does not give left out.
fn row_form(new: &NewJob, start: AddStart) -> BTreeMap<String, Value> {
    let checksums = new.checksums.iter().map(|checksum| {
        let (origin, algorithm) = (checksum.origin.name(), &checksum.algorithm);
        format!("{origin}:{algorithm}:{}", checksum.expected.to_hex())
    });
    let fields = [
        ("input", Some(json!(new.job.input.to_string()))),
        (
            "directory",
            new.job
                .directory
                .as_ref()
                .map(|folder| json!(folder_form(folder))),
        ),
        ("queue", new.job.queue.map(|queue| json!(queue.to_string()))),
        ("name", new.name.as_ref().map(|name| json!(name))),
        ("category", new.category.as_ref().map(|category| json!(category))),
        ("conflict", new.conflict.map(|policy| json!(policy))),
        ("maxConnections", new.max_connections.map(|count| json!(count))),
        ("downloadLimit", new.download_limit.map(|limit| json!(limit))),
        ("checksums", Some(json!(checksums.collect::<Vec<_>>()))),
        ("request", Some(Value::from_iter(request_form(&new.context)))),
        ("facts", facts_form(&new.facts)),
        ("paused", (start == AddStart::Paused).then_some(json!(true))),
        ("private", new.is_private_download.then_some(json!(true))),
    ];
    given(fields)
}

/// The facts the row gives, none when it gives none, so a row without
/// facts keeps the form it had before they counted.
fn facts_form(facts: &Facts) -> Option<Value> {
    let fields = [
        ("mime", facts.mime.as_ref().map(|mime| json!(mime))),
        ("size", facts.size.map(|size| json!(size))),
        (
            "suggestedName",
            facts.suggested_name.as_ref().map(|name| json!(name)),
        ),
    ];
    (!facts.is_empty()).then(|| Value::from_iter(given(fields)))
}

/// The request options, each secret by its name or whether it is given
/// alone, so no value the store seals is kept in the clear, even hashed.
/// Header names count case-folded, as a sorted multiset.
fn request_form(context: &RequestContext) -> BTreeMap<String, Value> {
    let mut headers: Vec<String> = context
        .headers
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect();
    headers.sort_unstable();
    let answers = context.answers.iter().map(|(field, _)| json!(field));
    let scheme = context
        .credentials
        .as_ref()
        .map(|credentials| match credentials.login {
            Login::Password { .. } => "password",
            Login::Bearer(_) => "bearer",
        });
    let is_unencrypted = context
        .credentials
        .as_ref()
        .map(|credentials| credentials.can_send_unencrypted);
    let fields = [
        ("headers", Some(Value::from_iter(headers))),
        ("answers", Some(Value::from_iter(answers))),
        ("cookies", context.cookies.as_ref().map(|_| json!(true))),
        ("referrer", context.referrer.as_ref().map(|_| json!(true))),
        ("userAgent", context.user_agent.as_ref().map(|agent| json!(agent))),
        ("credentials", scheme.map(|scheme| json!(scheme))),
        (
            "allowUnencrypted",
            is_unencrypted.map(|is_allowed| json!(is_allowed)),
        ),
        ("plugin", plugin_form(&context.plugin)),
    ];
    given(fields)
}

/// The plugin values by extension, each by its field ids alone, which the
/// store seals like the other secrets (A-96); none when the row sends none,
/// so a row from before plugin values keeps its fingerprint.
fn plugin_form(plugin: &PluginValues) -> Option<Value> {
    let by_extension = |list: &[(String, FieldPairs)]| -> Value {
        let ids = list.iter().map(|(extension, fields)| {
            let mut ids: Vec<&str> = fields.iter().map(|(id, _)| id.as_str()).collect();
            ids.sort_unstable();
            (extension.clone(), json!(ids))
        });
        Value::from_iter(ids.collect::<BTreeMap<_, _>>())
    };
    let is_given = !plugin.is_empty();
    is_given.then(|| {
        json!({
            "answers": by_extension(&plugin.answers),
            "stepOptions": by_extension(&plugin.step_options),
        })
    })
}
