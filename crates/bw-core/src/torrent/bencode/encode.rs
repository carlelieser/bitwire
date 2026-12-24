//! Writing bencode, the inverse of decoding.

use super::Value;

/// The bencode of `value`, dictionary entries in their given order.
pub fn encode(value: &Value<'_>) -> Vec<u8> {
    let mut output = Vec::new();
    write_value(value, &mut output);
    output
}

fn write_value(value: &Value<'_>, output: &mut Vec<u8>) {
    match value {
        Value::Integer(number) => output.extend_from_slice(format!("i{number}e").as_bytes()),
        Value::Bytes(bytes) => write_bytes(bytes, output),
        Value::List(items) => {
            output.push(b'l');
            items.iter().for_each(|item| write_value(item, output));
            output.push(b'e');
        }
        Value::Dict(dict) => {
            output.push(b'd');
            for (key, item) in dict.entries() {
                write_bytes(key, output);
                write_value(item, output);
            }
            output.push(b'e');
        }
    }
}

fn write_bytes(bytes: &[u8], output: &mut Vec<u8>) {
    output.extend_from_slice(bytes.len().to_string().as_bytes());
    output.push(b':');
    output.extend_from_slice(bytes);
}
