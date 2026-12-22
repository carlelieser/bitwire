//! Nested tables read from a settings source as values by dotted key.

use serde_json::{Map, Value};

/// `{"connections": {"per_job": 8}}` as `{"connections.per_job": 8}`. A
/// value that is not an object is kept whole, so a list stays a list.
pub fn flatten(value: Value) -> Map<String, Value> {
    let mut values = Map::new();
    if let Value::Object(table) = value {
        insert_all("", table, &mut values);
    }
    values
}

fn insert_all(prefix: &str, table: Map<String, Value>, values: &mut Map<String, Value>) {
    for (name, value) in table {
        let key = match prefix {
            "" => name,
            _ => format!("{prefix}.{name}"),
        };
        match value {
            Value::Object(inner) => insert_all(&key, inner, values),
            other => {
                values.insert(key, other);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn nested_tables_become_dotted_keys_and_lists_stay_whole() {
        let nested = json!({
            "connections": { "per_job": 8 },
            "proxy": { "manual": { "host": "p.example" } },
            "limits.download": "5MB",
            "tls": { "insecure_hosts": ["a.example"] },
        });

        let flat = flatten(nested);

        assert_eq!(
            Value::Object(flat),
            json!({
                "connections.per_job": 8,
                "proxy.manual.host": "p.example",
                "limits.download": "5MB",
                "tls.insecure_hosts": ["a.example"],
            })
        );
    }

    #[test]
    fn a_value_that_is_not_a_table_has_no_keys() {
        assert!(flatten(json!([1, 2])).is_empty());
    }
}
