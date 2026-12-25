//! Where a method's result may hold text of any value: each field of its
//! schema whose type is a string with no fixed list of values.

use serde_json::Value;

/// The paths of `method`'s free texts, such as `plugins[].id`, sorted.
pub fn free_texts(method: &str) -> Vec<String> {
    let document = bw_rpc::openrpc_document();
    let methods = document["methods"].as_array().expect("methods");
    let method = methods
        .iter()
        .find(|each| each["name"] == method)
        .expect("the method");
    let mut found = Vec::new();
    walk(&document, &method["result"]["schema"], "", &mut found);
    found.sort();
    found.dedup();
    found
}

fn walk(document: &Value, schema: &Value, at: &str, found: &mut Vec<String>) {
    let schema = resolved(document, schema);
    if is_free_text(schema) {
        found.push(at.to_owned());
    }
    let variants = ["anyOf", "oneOf", "allOf"]
        .into_iter()
        .filter_map(|key| schema[key].as_array());
    for variant in variants.flatten() {
        walk(document, variant, at, found);
    }
    for (name, field) in schema["properties"].as_object().into_iter().flatten() {
        let path = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}.{name}")
        };
        walk(document, field, &path, found);
    }
    if let Some(items) = schema.get("items") {
        walk(document, items, &format!("{at}[]"), found);
    }
}

fn resolved<'a>(document: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some(target) => {
            let name = target.strip_prefix("#/components/schemas/").expect("a component");
            &document["components"]["schemas"][name]
        }
        None => schema,
    }
}

fn is_free_text(schema: &Value) -> bool {
    let types = match &schema["type"] {
        Value::Array(types) => types.clone(),
        single => vec![single.clone()],
    };
    let is_fixed = schema.get("enum").is_some() || schema.get("const").is_some();
    types.contains(&Value::from("string")) && !is_fixed
}
