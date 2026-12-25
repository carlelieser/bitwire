//! Checks a document against a result schema of api/bitwire-rpc.json, for
//! the keywords that file uses. Any other keyword is itself a violation,
//! so a schema this cannot read never passes.

use serde_json::{Map, Value};

const OPENRPC: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/bitwire-rpc.json"));

/// Keywords that say nothing a document must hold.
const NOTES: &[&str] = &["description", "default", "format", "title", "examples"];

/// Where `document` breaks the result schema of `method`; empty when it holds.
pub fn violations_of_result(method: &str, document: &Value) -> Vec<String> {
    let root: Value = serde_json::from_str(OPENRPC).expect("api/bitwire-rpc.json is JSON");
    let methods = root["methods"].as_array().expect("methods");
    let found = methods.iter().find(|entry| entry["name"] == method);
    let schema = found.unwrap_or_else(|| panic!("no method {method}"))["result"]["schema"].clone();
    let mut checker = Checker {
        root: &root,
        found: Vec::new(),
    };
    checker.check(document, &schema, "$");
    checker.found
}

/// Where `document` breaks the schema of a CLI document, `api/cli/{name}.json`.
pub fn violations_of_cli(name: &str, document: &Value) -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/cli");
    let text = std::fs::read_to_string(format!("{path}/{name}.json")).expect("a CLI schema");
    let schema: Value = serde_json::from_str(&text).expect("a CLI schema is JSON");
    let mut checker = Checker {
        root: &schema,
        found: Vec::new(),
    };
    checker.check(document, &schema, "$");
    checker.found
}

/// The value at one place and the schema it is held to.
struct At<'a> {
    value: &'a Value,
    keywords: &'a Map<String, Value>,
    place: &'a str,
}

struct Checker<'a> {
    root: &'a Value,
    found: Vec<String>,
}

impl Checker<'_> {
    fn check(&mut self, value: &Value, schema: &Value, place: &str) {
        let keywords = match schema {
            Value::Bool(true) => return,
            Value::Bool(false) => return self.found.push(format!("{place}: no value is allowed")),
            Value::Object(keywords) => keywords,
            other => return self.found.push(format!("{place}: {other} is not a schema")),
        };
        let at = At {
            value,
            keywords,
            place,
        };
        for (keyword, rule) in keywords {
            if !NOTES.contains(&keyword.as_str()) {
                self.keyword(&at, keyword, rule);
            }
        }
    }

    fn keyword(&mut self, at: &At<'_>, keyword: &str, rule: &Value) {
        let (value, place) = (at.value, at.place);
        match keyword {
            "$ref" => {
                let schema = resolve(self.root, rule);
                self.check(value, schema, place);
            }
            "type" if !is_of_type(value, rule) => {
                self.found.push(format!("{place}: {value} is not of type {rule}"))
            }
            "enum" if !rule.as_array().is_some_and(|allowed| allowed.contains(value)) => {
                self.found.push(format!("{place}: {value} is not one of {rule}"));
            }
            "const" if value != rule => self.found.push(format!("{place}: {value} is not {rule}")),
            "minimum" | "maximum" => self.bound(at, keyword, rule),
            "properties" | "required" | "additionalProperties" => self.object(at, keyword, rule),
            "items" => {
                for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                    self.check(item, rule, &format!("{place}[{index}]"));
                }
            }
            "anyOf" | "oneOf" => self.choice(at, keyword, rule),
            "type" | "enum" | "const" => {}
            other => self
                .found
                .push(format!("{place}: the keyword {other} is not checked here")),
        }
    }

    fn bound(&mut self, at: &At<'_>, keyword: &str, rule: &Value) {
        let (Some(number), Some(bound)) = (at.value.as_f64(), rule.as_f64()) else {
            return;
        };
        let is_within = if keyword == "minimum" {
            number >= bound
        } else {
            number <= bound
        };
        if !is_within {
            self.found
                .push(format!("{}: {} is past the {keyword} {rule}", at.place, at.value));
        }
    }

    fn object(&mut self, at: &At<'_>, keyword: &str, rule: &Value) {
        let Value::Object(object) = at.value else {
            return;
        };
        let declared = at.keywords.get("properties").and_then(Value::as_object);
        let is_declared = |name: &str| declared.is_some_and(|declared| declared.contains_key(name));
        match keyword {
            "required" => {
                let names = rule.as_array().into_iter().flatten().filter_map(Value::as_str);
                for name in names.filter(|name| !object.contains_key(*name)) {
                    self.found.push(format!("{}: {name} is missing", at.place));
                }
            }
            "properties" => {
                for (name, value) in object.iter().filter(|(name, _)| is_declared(name)) {
                    let schema = &declared.expect("declared")[name];
                    self.check(value, schema, &format!("{}.{name}", at.place));
                }
            }
            _ => {
                for (name, value) in object.iter().filter(|(name, _)| !is_declared(name)) {
                    self.check(value, rule, &format!("{}.{name}", at.place));
                }
            }
        }
    }

    fn choice(&mut self, at: &At<'_>, keyword: &str, rule: &Value) {
        let options = rule.as_array().expect("a list of schemas");
        let holding = options
            .iter()
            .filter(|schema| {
                let mut alone = Checker {
                    root: self.root,
                    found: Vec::new(),
                };
                alone.check(at.value, schema, at.place);
                alone.found.is_empty()
            })
            .count();
        let holds = if keyword == "oneOf" {
            holding == 1
        } else {
            holding >= 1
        };
        if !holds {
            self.found.push(format!(
                "{}: {} matches {holding} of the {keyword} schemas",
                at.place, at.value
            ));
        }
    }
}

fn resolve<'a>(root: &'a Value, reference: &Value) -> &'a Value {
    let pointer = reference.as_str().and_then(|text| text.strip_prefix('#'));
    let pointer = pointer.unwrap_or_else(|| panic!("{reference} is not a local reference"));
    root.pointer(pointer)
        .unwrap_or_else(|| panic!("{reference} names nothing"))
}

fn is_of_type(value: &Value, rule: &Value) -> bool {
    let named = |name: &str| match name {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "number" => value.is_number(),
        "integer" => value.is_i64() || value.is_u64(),
        other => panic!("no JSON type {other}"),
    };
    match rule {
        Value::String(name) => named(name),
        Value::Array(names) => names.iter().filter_map(Value::as_str).any(named),
        other => panic!("{other} is not a type"),
    }
}
